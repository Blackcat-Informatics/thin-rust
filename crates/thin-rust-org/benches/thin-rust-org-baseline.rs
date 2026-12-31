// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Read documents into a list of events and through a visitor, with a fresh and with a
//! prepared reader, and count what each one allocates.

#![forbid(unsafe_code)]
#![expect(clippy::print_stdout, reason = "the benchmark reports its allocations")]

use std::time::Duration;

use thin_rust_alloc_probe::{CountingAllocator, measure_repeat};
use thin_rust_org::{Event, EventKind, Limits, OrgError, Reader, VisitError, parse};
use thin_rust_testkit::bench::{Bench, Throughput, bench_group, bench_main, black_box};

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;

const WORDS: [&str; 4] = ["TODO", "NEXT", "WAIT", "DONE"];
const LIMITS: Limits = Limits {
    source_bytes: 1 << 24,
    occurrences: 1 << 22,
    heading_level: 64,
    task_words: 8,
    task_word_bytes: 16,
};

/// Reads the parts of an event that an index of links and headings needs.
fn weigh(event: &Event) -> usize {
    event.range.len()
        + match &event.kind {
            EventKind::Heading { title, parent, .. } => title.len() + parent.unwrap_or(0),
            EventKind::Link { path, .. } => path.len(),
            _ => 0,
        }
}

fn collected(source: &str) -> usize {
    parse(source, &WORDS, LIMITS).map_or(1, |events| events.iter().map(weigh).sum())
}

/// The visitor drops its sum where the source is refused, as `parse` drops its list.
fn visited(reader: &mut Reader<'_>, source: &str) -> usize {
    let mut total = 0;
    let end = reader.visit(source, |event| {
        total += weigh(&event);
        Ok::<(), core::convert::Infallible>(())
    });
    end.map_or(1, |()| total)
}

/// Checks each form before timing. The forms give 1 for a refused document, which a timing
/// would not show, so each one must end with `refusal` and no other error, and the forms
/// must agree on the events. The first visit finds `reader` new, the later ones prepared.
fn check(name: &str, source: &str, reader: &mut Reader<'_>, refusal: Option<OrgError>) {
    assert_eq!(
        parse(source, &WORDS, LIMITS).err(),
        refusal,
        "{name}: collecting"
    );
    for form in ["fresh", "prepared"] {
        let end = reader.visit(source, |_| Ok::<(), core::convert::Infallible>(()));
        assert_eq!(
            end.err(),
            refusal.map(VisitError::Input),
            "{name}: the {form} visit"
        );
        assert_eq!(
            visited(reader, source),
            collected(source),
            "{name}: the {form} visit agrees with collecting"
        );
    }
}

fn documents(c: &mut Bench) {
    let note = "* TODO [#A] Write :work:\nDEADLINE: <2024-01-01 Mon 09:00>\n- [ ] see [[notes.org][the notes]]\n";
    let wide = "* TODO A heading :tag:\ntext of the entry\n".repeat(5000);
    let mut deep = String::new();
    for _ in 0..100 {
        for level in 1..=50 {
            deep += &"*".repeat(level);
            deep += " NEXT Part\ntext\n";
        }
    }
    let links = "see [[a.org][one]] and [[b.org]] of <2024-01-01> in [cite:@k]\n".repeat(4000);
    // The hour of a timestamp has two digits, so the last line ends the document early.
    let late = links.clone() + "<2024-01-01 9:00>\n";
    let refusal = OrgError::UndecidedSpelling {
        offset: links.len() + "<2024-01-01 ".len(),
    };
    for (name, source, refusal) in [
        ("note", note, None),
        ("wide outline", &wide, None),
        ("deep outline", &deep, None),
        ("dense links", &links, None),
        ("late refusal", &late, Some(refusal)),
    ] {
        let (Ok(mut kept), Ok(empty)) = (Reader::new(&WORDS, LIMITS), Reader::new(&WORDS, LIMITS))
        else {
            continue;
        };
        check(name, source, &mut kept, refusal);
        println!("{name}, {} bytes", source.len());
        let mut group = c.benchmark_group(name);
        group.sample_size(25);
        group.warm_up_time(Duration::from_millis(100));
        group.measurement_time(Duration::from_millis(400));
        group.throughput(Throughput::Bytes(source.len() as u64));
        let forms: &mut [(&str, &mut dyn FnMut() -> usize)] = &mut [
            ("collected", &mut || collected(source)),
            ("fresh visit", &mut || {
                Reader::new(&WORDS, LIMITS).map_or(0, |mut reader| visited(&mut reader, source))
            }),
            ("prepared visit", &mut || visited(&mut kept, source)),
        ];
        for (form, work) in forms {
            println!("{name}/{form}: {}", measure_repeat(&mut *work).1);
            group.bench_function(*form, |b| b.iter(|| black_box(work())));
        }
        group.finish();
        println!(
            "{name}: {} bytes of capacity kept, {} for the task words",
            kept.capacity_bytes(),
            empty.capacity_bytes()
        );
    }
}

bench_group!(benches, documents);
bench_main!(benches);
