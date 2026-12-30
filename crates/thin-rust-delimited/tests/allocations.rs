// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Caller storage suffices for replay, unescaping, line framing and refusal.

#![forbid(unsafe_code)]

use std::hint::black_box;
use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow, Measurement};
use thin_rust_delimited::{
    Dialect, End, Error, FragmentReader, Limits, Quote, Reader, VisitError, Width, Writer, lines,
};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

#[test]
fn replay_uses_only_caller_storage() -> Result<(), Error> {
    let input = black_box("α,\"a\"\"b\"\r\n,δ\n");
    let mut out = [0; 32];
    let mut scratch = [0; 3];
    let window = CurrentThreadWindow::open();
    let mut reader = Reader::new(
        input.as_bytes(),
        Dialect::CSV,
        Limits::UNBOUNDED,
        Width::First,
    )?;
    let mut writer = Writer::new(Dialect::CSV)?;
    let mut at = 0;
    while let Some(field) = reader.next_field()? {
        let next = writer.prepare(
            field.decode(&mut scratch)?,
            Quote::Minimal,
            field.end(),
            || false,
        )?;
        let end = at + next.needed();
        next.emit(|part| {
            let start = at;
            at += part.len();
            out[start..at].copy_from_slice(part);
        });
        assert_eq!(at, end);
    }
    let refused = black_box(writer.write(Some(input), Quote::Bare, End::Lf, &mut []));
    let bytes: usize = lines(input, b'\n')?
        .map(|line| black_box(line.value).len())
        .sum();
    assert_eq!(window.close(), Measurement::default());
    assert_eq!(&out[..at], input.as_bytes());
    assert!(refused.is_err());
    assert_eq!(bytes, input.len());
    Ok(())
}

#[test]
fn a_long_split_field_needs_only_the_reader() -> Result<(), VisitError<()>> {
    // Four million bytes of characters and doubled quotes in chunks of 1 to 7 bytes.
    let unit = "plain é 😀 \"\"".as_bytes();
    let copies = 4_000_000 / unit.len();
    assert!(size_of::<FragmentReader>() <= 512);
    let window = CurrentThreadWindow::open();
    let mut reader = FragmentReader::new(Dialect::CSV, Limits::UNBOUNDED, Width::First)?;
    let (mut raw, mut text, mut longest) = (0, 0, 0);
    let mut visit = |part: thin_rust_delimited::Fragment<'_>| {
        raw += part.raw().len();
        text += part.text().len();
        longest = longest.max(part.raw().len());
        Ok(())
    };
    reader.feed(b"\"", &mut visit)?;
    let mut at = 0;
    let mut size = 1;
    while at < copies * unit.len() {
        let from = at % unit.len();
        let chunk = &unit[from..unit.len().min(from + size)];
        reader.feed(chunk, &mut visit)?;
        at += chunk.len();
        size = size % 7 + 1;
    }
    reader.feed(b"\"", &mut visit)?;
    let summary = reader.finish(&mut visit)?;
    assert_eq!(window.close(), Measurement::default());
    assert_eq!((summary.records, summary.width), (1, Some(1)));
    assert_eq!(raw, copies * unit.len() + 2);
    assert_eq!(text, copies * (unit.len() - 1));
    assert!(longest <= 7);
    Ok(())
}
