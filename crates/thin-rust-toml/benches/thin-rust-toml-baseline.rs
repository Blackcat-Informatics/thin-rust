// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Read, write and rewrite documents in fresh and in prepared storage, count what each
//! one allocates, and compare the byte scans of the reader with safe alternatives.

#![forbid(unsafe_code)]
#![expect(
    clippy::panic,
    clippy::print_stdout,
    reason = "the benchmark reports its allocations and ends where a document is refused"
)]

use std::{fmt::Write as _, time::Duration};
use thin_rust_alloc_probe::{CountingAllocator, measure_repeat};
use thin_rust_byte_search::{find_byte, find_byte2_or_below};
use thin_rust_testkit::bench::{Bench, Throughput, bench_group, bench_main, black_box};
use thin_rust_toml::{Event, ReadLimits, ReadScratch, Reader, WriteLimits, WriteScratch, Writer};

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;

type Failure = Box<dyn std::error::Error>;
type Work<'w> = (&'static str, &'w mut dyn FnMut() -> Result<usize, Failure>);

/// Prints what each form allocates and times it. The first call of a form prepares the
/// storage that it keeps, and nothing counts it.
fn compare(c: &mut Bench, name: &str, bytes: usize, forms: &mut [Work<'_>]) -> Result<(), Failure> {
    let mut group = c.benchmark_group(name);
    group.sample_size(25);
    group.warm_up_time(Duration::from_millis(100));
    group.measurement_time(Duration::from_millis(400));
    group.throughput(Throughput::Bytes(bytes as u64));
    for (form, work) in forms {
        let (found, counted) = measure_repeat(|| work().map_err(|error| error.to_string()));
        found?;
        println!("{name}/{form}: {counted}");
        group.bench_function(*form, |b| b.iter(|| black_box(work().unwrap_or(0))));
    }
    group.finish();
    Ok(())
}

const READ: ReadLimits = ReadLimits {
    input_bytes: 1 << 24,
    scalar_bytes: 1 << 20,
    depth: 16,
    events: 1 << 24,
    retained_bytes: 1 << 24,
};
const WRITE: WriteLimits = WriteLimits {
    depth: 16,
    events: 1 << 24,
    retained_bytes: 1 << 24,
    output_bytes: 1 << 24,
};

fn read(input: &str, scratch: ReadScratch) -> Result<(usize, ReadScratch), Failure> {
    let mut reader = Reader::new_in(input.as_bytes(), READ, scratch);
    let mut total = 0;
    while let Some(located) = reader.next_event()? {
        total += 1 + black_box(located.text).map_or(0, |text| text.len());
    }
    Ok((total, reader.into_scratch()))
}

fn write(
    events: &[Event<'_>],
    out: &mut String,
    scratch: WriteScratch,
) -> Result<WriteScratch, Failure> {
    let mut writer = Writer::new_in(out, WRITE, scratch);
    for &event in events {
        writer.event(event)?;
    }
    let (finished, scratch) = writer.finish_into();
    finished?;
    Ok(scratch)
}

fn rewrite(
    input: &str,
    out: &mut String,
    (read, write): (ReadScratch, WriteScratch),
) -> Result<(ReadScratch, WriteScratch), Failure> {
    let mut reader = Reader::new_in(input.as_bytes(), READ, read);
    let mut writer = Writer::new_in(out, WRITE, write);
    while let Some(located) = reader.next_event()? {
        writer.event(located.event)?;
    }
    let (finished, write) = writer.finish_into();
    finished?;
    Ok((reader.into_scratch(), write))
}

/// Gives the events of `input`. It checks the results before timing, so that a reader or
/// writer that returns less than the document cannot produce a successful measurement.
fn checked_events<'i>(name: &str, input: &'i str) -> Result<Vec<Event<'i>>, Failure> {
    let mut events = Vec::new();
    let mut total = 0;
    let mut reader = Reader::new(input.as_bytes(), READ);
    while let Some(located) = reader.next_event()? {
        events.push(located.event);
        total += 1 + located.text.map_or(0, |text| text.len());
    }

    // The expected count comes from the text, not from the reader: each key and its value
    // are separated by " = ", and each key emits one key-value event, also inside an
    // inline table. A reader that returns no events fails this check.
    let key_values = events
        .iter()
        .filter(|event| matches!(event, Event::KeyValue))
        .count();
    assert_eq!(
        key_values,
        input.matches(" = ").count(),
        "{name}: one key-value event per separator"
    );
    let (fresh, warm) = read(input, ReadScratch::new())?;
    assert_eq!(fresh, total, "{name}: the fresh read's events");
    assert_eq!(
        read(input, warm)?.0,
        total,
        "{name}: the prepared read's events"
    );
    let mut written = String::new();
    write(&events, &mut written, WriteScratch::new())?;
    let mut echoed = Vec::new();
    let mut reread = Reader::new(written.as_bytes(), READ);
    while let Some(located) = reread.next_event()? {
        echoed.push(located.event);
    }
    assert_eq!(echoed, events, "{name}: the writer reproduces the events");
    Ok(events)
}

fn document(c: &mut Bench, name: &str, input: &str) -> Result<(), Failure> {
    let events = checked_events(name, input)?;
    let mut kept = ReadScratch::new();
    compare(
        c,
        &format!("{name}, read"),
        input.len(),
        &mut [
            ("fresh", &mut || Ok(read(input, ReadScratch::new())?.0)),
            ("prepared", &mut || {
                let (total, back) = read(input, core::mem::take(&mut kept))?;
                kept = back;
                Ok(total)
            }),
        ],
    )?;
    println!("{name}: {} bytes of capacity kept", kept.capacity_bytes());

    // An output that is used again has the capacity of the first call, so that its
    // counts are those of the scratch alone.
    let (mut first, mut second) = (String::new(), String::new());
    let mut kept = WriteScratch::new();
    compare(
        c,
        &format!("{name}, write"),
        input.len(),
        &mut [
            ("fresh, new output", &mut || {
                let mut out = String::new();
                write(&events, &mut out, WriteScratch::new())?;
                Ok(out.len())
            }),
            ("fresh, same output", &mut || {
                first.clear();
                write(&events, &mut first, WriteScratch::new())?;
                Ok(first.len())
            }),
            ("prepared, same output", &mut || {
                second.clear();
                kept = write(&events, &mut second, core::mem::take(&mut kept))?;
                Ok(second.len())
            }),
        ],
    )?;
    println!("{name}: {} bytes of capacity kept", kept.capacity_bytes());

    let mut kept = Default::default();
    compare(
        c,
        &format!("{name}, rewrite"),
        input.len(),
        &mut [
            ("fresh, new output", &mut || {
                let mut out = String::new();
                rewrite(input, &mut out, Default::default())?;
                Ok(out.len())
            }),
            ("prepared, same output", &mut || {
                first.clear();
                kept = rewrite(input, &mut first, core::mem::take(&mut kept))?;
                Ok(first.len())
            }),
        ],
    )
}

/// The start of `input` that is UTF-8 without U+007F, in the two passes of the reader.
/// Each form gives text, because the reader needs it: safe code gets a `str` from a
/// check of all its bytes alone, so no form can leave a part out of that pass.
fn utf8_first(input: &[u8]) -> &str {
    let text = core::str::from_utf8(input).unwrap_or_default();
    let end = find_byte(text.as_bytes(), 0x7f).unwrap_or(text.len());
    text.get(..end).unwrap_or_default()
}

/// The same two passes in the other order.
fn delete_first(input: &[u8]) -> &str {
    let end = find_byte(input, 0x7f).unwrap_or(input.len());
    core::str::from_utf8(&input[..end]).unwrap_or_default()
}

/// UTF-8 first, then one test of all bytes for U+007F without an early end.
fn delete_without_exit(input: &[u8]) -> &str {
    let text = core::str::from_utf8(input).unwrap_or_default();
    let found = text
        .bytes()
        .fold(0, |found, byte| found | u8::from(byte == 0x7f));
    if found != 0 { utf8_first(input) } else { text }
}

fn scans(c: &mut Bench) -> Result<(), Failure> {
    let ascii = "key = \"plain text of a value\"\n".repeat(2000);
    let mixed = "key = \"Gr\u{fc}\u{df}e \u{2014} \u{4f60}\u{597d}\"\n".repeat(2000);
    let mut late = ascii.clone();
    late.push('\u{e9}');
    for (name, input) in [
        ("64 bytes of ASCII", &ascii.as_bytes()[..64]),
        ("ASCII", ascii.as_bytes()),
        ("mixed text", mixed.as_bytes()),
        ("ASCII, last character not", late.as_bytes()),
    ] {
        compare(
            c,
            &format!("whole input, {name}"),
            input.len(),
            &mut [
                ("UTF-8, then U+007F", &mut || {
                    Ok(utf8_first(black_box(input)).len())
                }),
                ("U+007F, then UTF-8", &mut || {
                    Ok(delete_first(black_box(input)).len())
                }),
                ("UTF-8, then U+007F to the end", &mut || {
                    Ok(delete_without_exit(black_box(input)).len())
                }),
            ],
        )?;
    }
    let stop = |&byte: &u8| byte == b'"' || byte == b'\\' || byte < 0x20;
    let blocks = |text: &[u8]| find_byte2_or_below(text, b'"', b'\\', 0x20).unwrap_or(text.len());
    for length in [4, 12, 24, 48, 200, 4000] {
        let text = [vec![b'x'; length], vec![b'"'; 64]].concat();
        compare(
            c,
            &format!("string of {length} bytes"),
            length,
            &mut [
                ("blocks of 32 bytes", &mut || Ok(blocks(black_box(&text)))),
                ("byte by byte", &mut || {
                    Ok(black_box(&text).iter().position(stop).unwrap_or(0))
                }),
                ("16 bytes one by one, then blocks", &mut || {
                    let text = black_box(&text);
                    let near = text.iter().take(16).position(stop);
                    Ok(near.unwrap_or_else(|| 16 + blocks(&text[16..])))
                }),
            ],
        )?;
    }
    Ok(())
}

fn documents(c: &mut Bench) -> Result<(), Failure> {
    let small = "\
# service
name = \"router\"
[listen]
host = \"127.0.0.1\"
port = 8080
[[route]]
path = \"/a\"
to = { host = \"one\", weight = 2 }
[[route]]
path = \"/b\\u002Fc\"
to = { host = \"two\", weight = 1 }
";
    let mut tables = String::new();
    for index in 0..2000 {
        write!(
            tables,
            "[group.table{index}]\nname = \"n{index}\"\nsize = {index}\n"
        )?;
    }
    let elements = "[[record]]\nname = \"n\"\nsize = 1\nplace.x = 2\nplace.y = 3\n".repeat(2000);
    let plain = "text of a paragraph without an escape ".repeat(100);
    let strings = format!("[[note]]\ntext = \"{plain}\"\n").repeat(50);
    let escaped = format!("[[note]]\ntext = \"{plain}\\n{plain}\"\n").repeat(25);
    for (name, input) in [
        ("small document", small),
        ("many tables", &tables),
        ("repeated elements", &elements),
        ("long strings", &strings),
        ("long strings with an escape", &escaped),
    ] {
        document(c, name, input)?;
    }
    scans(c)
}

fn run(c: &mut Bench) {
    if let Err(error) = documents(c) {
        panic!("{error}");
    }
}

bench_group!(benches, run);
bench_main!(benches);
