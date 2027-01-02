// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Write documents with a fresh and with a kept workspace into one output string, and
//! count what each form allocates.

#![forbid(unsafe_code)]
#![expect(
    clippy::panic,
    clippy::print_stdout,
    reason = "the benchmark reports its allocations and ends where a document is refused"
)]

use std::time::Duration;
use thin_rust_alloc_probe::{CountingAllocator, measure_repeat};
use thin_rust_testkit::bench::{Bench, Throughput, bench_group, bench_main, black_box};
use thin_rust_yaml::{Error, Event, Layout, Limits, Properties, Style, Workspace, Writer};

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;

const LIMITS: Limits = Limits {
    output: 1 << 24,
    depth: 256,
    retained: 1 << 16,
};
const NONE: Properties<'static> = Properties {
    anchor: None,
    tag: None,
};

/// The name of a form and one call of it.
type Form<'w> = (&'static str, &'w mut dyn FnMut() -> Result<usize, Error>);

fn write(events: &[Event<'_>], out: &mut String, kept: &mut Workspace) -> Result<usize, Error> {
    out.clear();
    let mut writer = Writer::new(out, LIMITS, kept);
    for event in black_box(events) {
        writer.event(event)?;
    }
    writer.finish()?;
    Ok(out.len())
}

/// Checks the text before timing, then times both forms.
fn document(c: &mut Bench, name: &str, root: &[Event<'_>], expected: &str) {
    let start = Event::DocumentStart { explicit: false };
    let end = Event::DocumentEnd { explicit: false };
    let events = [&[start], root, &[end]].concat();
    let (mut out, mut kept) = (String::new(), Workspace::default());
    if let Err(error) = write(&events, &mut out, &mut kept) {
        panic!("{name}: {error}");
    }
    assert_eq!(out, expected, "{name}");

    let mut group = c.benchmark_group(name);
    group.sample_size(25);
    group.warm_up_time(Duration::from_millis(50));
    group.measurement_time(Duration::from_millis(200));
    group.throughput(Throughput::Bytes(expected.len() as u64));
    let mut forms: [Form<'_>; 2] = [
        ("fresh workspace", &mut || {
            let mut out = String::new();
            write(&events, &mut out, &mut Workspace::default())
        }),
        ("kept workspace", &mut || {
            write(&events, &mut out, &mut kept)
        }),
    ];
    for (form, work) in &mut forms {
        let (written, counted) = measure_repeat(&mut *work);
        assert_eq!(written, Ok(expected.len()), "{name}");
        println!("{name}/{form}: {counted}");
        group.bench_function(*form, |b| b.iter(|| black_box(work())));
    }
    group.finish();
}

const fn scalar(value: &str, style: Style) -> Event<'_> {
    Event::Scalar {
        properties: NONE,
        value,
        style,
    }
}

const fn text(value: &str) -> Event<'_> {
    scalar(value, Style::Text)
}

const fn sequence(layout: Layout) -> Event<'static> {
    Event::SequenceStart {
        properties: NONE,
        layout,
    }
}

const fn mapping(layout: Layout) -> Event<'static> {
    Event::MappingStart {
        properties: NONE,
        layout,
    }
}

fn record(layout: Layout) -> Vec<Event<'static>> {
    vec![
        mapping(layout),
        text("id"),
        scalar("1207", Style::Plain),
        text("name"),
        text("depot north"),
        text("active"),
        scalar("true", Style::Plain),
        text("opened"),
        text("2026-01-02"),
        text("tags"),
        sequence(layout),
        text("rail"),
        text("yes"),
        text("night, day"),
        Event::SequenceEnd,
        Event::MappingEnd,
    ]
}

fn documents(c: &mut Bench) {
    document(
        c,
        "small record, block",
        &record(Layout::Block),
        "id: 1207\nname: depot north\nactive: true\nopened: '2026-01-02'\ntags:\n- rail\n- 'yes'\n- night, day\n",
    );
    document(
        c,
        "small record, flow",
        &record(Layout::Flow),
        "{id: 1207, name: depot north, active: true, opened: '2026-01-02', tags: [rail, 'yes', 'night, day']}\n",
    );

    let words: Vec<String> = (0..4096).map(|n| format!("item {n}")).collect();
    let list = |layout| {
        let items = words.iter().map(|word| text(word));
        let mut events = vec![sequence(layout)];
        events.extend(items);
        events.push(Event::SequenceEnd);
        events
    };
    let block: String = words.iter().flat_map(|word| ["- ", word, "\n"]).collect();
    document(
        c,
        "4,096 short strings, block",
        &list(Layout::Block),
        &block,
    );
    let flow = format!("[{}]\n", words.join(", "));
    document(c, "4,096 short strings, flow", &list(Layout::Flow), &flow);

    let plain = "plain words of a long value ".repeat(2341) + "end";
    document(
        c,
        "one plain field of 64 KiB",
        &[text(&plain)],
        &format!("{plain}\n"),
    );
    let prose = "One clause, then another. It's here: done. ".repeat(1525) + "end";
    let quoted = format!("'{}'\n", prose.replace('\'', "''"));
    document(c, "one field of prose, 64 KiB", &[text(&prose)], &quoted);
    let tabs = "a field\twith \"marks\" ".repeat(3121) + "end";
    let escaped = format!("\"{}\"\n", tabs.replace('"', "\\\"").replace('\t', "\\t"));
    document(
        c,
        "one field with escapes, 64 KiB",
        &[text(&tabs)],
        &escaped,
    );
    let lines = "a line of some source text\n".repeat(2428);
    let literal = format!("|\n{}", "  a line of some source text\n".repeat(2428));
    document(c, "one literal of 64 KiB", &[text(&lines)], &literal);
    let greek = "Η ταχεία αλεπού πηδά ".repeat(1725) + "τέλος";
    document(
        c,
        "one field of Greek, 64 KiB",
        &[text(&greek)],
        &format!("{greek}\n"),
    );

    let mut nested = vec![sequence(Layout::Block); 128];
    nested.push(text("v"));
    nested.extend([Event::SequenceEnd; 128]);
    document(c, "128 levels", &nested, &("- ".repeat(128) + "v\n"));
}

bench_group!(benches, documents);
bench_main!(benches);
