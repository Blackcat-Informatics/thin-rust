// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Reads arbitrary bytes as JSON. A read must not panic, and it must give the
//! same events and verdict when repeated. A document fed in two parts must give
//! the events of the whole document, and both readers must accept the same
//! documents. Sorted output must be stable, and a refused format must leave the
//! output as it was.

#![no_main]

use libfuzzer_sys::fuzz_target;
use thin_rust_json::{
    Error, Event, Formatter, Limits, Options, Reader, StreamReader, Writer, validate,
};

const LIMITS: Limits = Limits {
    input: 1 << 16,
    output: 1 << 19,
    depth: 64,
    work: 1 << 18,
};

fn options() -> Options<'static> {
    Options {
        limits: LIMITS,
        ..Options::default()
    }
}

/// Write the events of one reader as compact text.
fn whole(data: &[u8]) -> Result<String, Error> {
    let mut out = String::new();
    let mut writer = Writer::compact(&mut out, options());
    let mut reader = Reader::new(data, LIMITS)?;
    while let Some(event) = reader.next_event()? {
        writer.event(&event)?;
    }
    reader.finish()?;
    writer.finish()?;
    Ok(out)
}

fn split(parts: [&[u8]; 2]) -> Result<String, Error> {
    let mut out = String::new();
    let mut writer = Writer::compact(&mut out, options());
    let mut reader = StreamReader::new(LIMITS, LIMITS.input);
    for part in parts {
        reader.visit_chunk(part, |event: Event<'_>| writer.event(&event))?;
    }
    if let Some(event) = reader.finish()? {
        writer.event(&event)?;
    }
    writer.finish()?;
    Ok(out)
}

fuzz_target!(|input: (u16, &[u8])| {
    let (at, data) = input;
    let first = whole(data);
    assert_eq!(first, whole(data), "a read is deterministic");
    assert_eq!(first.is_ok(), validate(data, LIMITS).is_ok());
    let parts = data.split_at(usize::from(at).min(data.len()));
    let streamed = split([parts.0, parts.1]);
    assert_eq!(first.is_ok(), streamed.is_ok(), "both readers agree");
    if let (Ok(text), Ok(other)) = (&first, &streamed) {
        assert_eq!(text, other, "a split does not change the events");
    }
    let sorted = Options {
        limits: LIMITS,
        ..Options::sorted()
    };
    let mut once = String::from("+");
    match Formatter::default().format_into(data, sorted, &mut once) {
        Ok(()) => {
            assert!(first.is_ok(), "only a valid document formats");
            let mut twice = String::from("+");
            let again = Formatter::default().format_into(once[1..].as_bytes(), sorted, &mut twice);
            assert!(again.is_err() || once == twice, "sorted output is stable");
        }
        Err(_) => assert_eq!(once, "+", "a refusal restores the output"),
    }
});
