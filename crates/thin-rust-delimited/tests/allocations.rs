// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Caller storage suffices for replay, unescaping, line framing and refusal.

#![forbid(unsafe_code)]

use std::hint::black_box;
use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow, Measurement};
use thin_rust_delimited::{Dialect, End, Error, Limits, Quote, Reader, Width, Writer, lines};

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
