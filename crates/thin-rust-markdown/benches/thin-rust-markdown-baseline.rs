// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Read documents in fresh and in prepared storage, with a walk over all events, and
//! count what the document and the temporary storage take.

#![forbid(unsafe_code)]
#![expect(clippy::print_stdout, reason = "the benchmark reports its allocations")]

use std::time::Duration;

use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow, measure_repeat};
use thin_rust_markdown::{Document, Event, Limits, Scratch, Tag, parse, parse_in};
use thin_rust_testkit::bench::{Bench, Throughput, bench_group, bench_main, black_box};

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;

const LIMITS: Limits = Limits {
    length: 1 << 24,
    depth: 100,
    definitions: 1 << 16,
    nodes: 1 << 22,
};

fn named(name: &str) -> Option<&'static str> {
    match name {
        "amp" => Some("&"),
        "copy" => Some("\u{a9}"),
        _ => None,
    }
}

/// Reads each part of each event that a writer needs.
fn walk(document: &Document<'_>) -> usize {
    let mut total = 0;
    for (event, range) in document.events() {
        total += range.len()
            + match event {
                Event::Text(text) | Event::Html(text) => text.len(),
                Event::Start(Tag::Link { destination, .. }) => destination.len(),
                _ => 1,
            };
    }
    total
}

/// The lines `line(0)` to `line(count - 1)` in one string.
fn join(count: usize, line: impl Fn(usize) -> String) -> String {
    let mut out = String::new();
    for at in 0..count {
        out.push_str(&line(at));
    }
    out
}

fn documents(c: &mut Bench) {
    let note =
        "# Note\n\nSome *short* text with a [link](/a) and `code`.\n\n- one\n- two &amp; three\n";
    let references = join(1000, |at| {
        format!("See [entry {at}] and [the *same* one][Entry {at}].\n\n")
    }) + &join(1000, |at| {
        format!("[entry {at}]: /page/{at} 'Title {at}'\n")
    });
    let table = "name|size|note\n-|-:|:-:\n".to_owned() + &"a\\|b|12|*c* `d\\|e`\n".repeat(2000);
    let lists = join(100, |_| {
        join(20, |level| {
            format!("{}- item *{level}*\n", "  ".repeat(level))
        }) + "\n"
    });
    let prose = "A paragraph of *plain* text with **some** words, a [link](/a 'b') and an\nescape \\* in it.\n\n> A quote.\n\n"
        .repeat(4000);
    let delimiters = "*a **b _c [d ~~e ".repeat(4000);
    for (name, source) in [
        ("note", note),
        ("references", &references),
        ("table", &table),
        ("deep lists", &lists),
        ("large document", &prose),
        ("unfinished delimiters", &delimiters),
    ] {
        let window = CurrentThreadWindow::open();
        let document = parse(source, LIMITS, named);
        let held = window.close_detailed().measurement.retained_bytes;
        println!(
            "{name}, {} bytes: the document holds {held} bytes",
            source.len()
        );
        drop(document);
        let mut scratch = Scratch::new();
        let read = |scratch: &mut Scratch| {
            parse_in(source, LIMITS, named, scratch).map_or(0, |document| walk(&document))
        };
        let mut group = c.benchmark_group(name);
        group.sample_size(25);
        group.warm_up_time(Duration::from_millis(100));
        group.measurement_time(Duration::from_millis(400));
        group.throughput(Throughput::Bytes(source.len() as u64));
        let forms: &mut [(&str, &mut dyn FnMut() -> usize)] = &mut [
            ("fresh", &mut || read(&mut Scratch::new())),
            ("prepared", &mut || read(&mut scratch)),
        ];
        for (form, work) in forms {
            println!("{name}/{form}: {}", measure_repeat(&mut *work).1);
            group.bench_function(*form, |b| b.iter(|| black_box(work())));
        }
        group.finish();
        println!(
            "{name}: {} bytes of capacity kept",
            scratch.capacity_bytes()
        );
    }
}

bench_group!(benches, documents);
bench_main!(benches);
