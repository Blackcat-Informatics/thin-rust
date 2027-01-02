// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Measure reading a pointer's tokens and escaping and unescaping one token.

#![forbid(unsafe_code)]

use std::hint::black_box;
use std::io::{self, Write as _};
use std::time::Instant;

use thin_rust_json_pointer::{Tokens, decode_token_to_slice, encode_token_to_slice};

/// One named operation and the closure that performs it once.
type Work<'a> = Box<dyn FnMut() + 'a>;

#[expect(
    clippy::disallowed_methods,
    reason = "the table is this benchmark's result on standard output"
)]
fn main() -> io::Result<()> {
    let mut out = io::stdout().lock();
    writeln!(out, "operation calls median_ns min_ns max_ns")?;
    let pointer = "/components/0/a~1b/m~0n/items/12/name";
    let (mut encoded, mut decoded) = ([0; 64], [0; 64]);
    let mut operations: [(&str, Work<'_>); 3] = [
        (
            "tokens-of-seven",
            Box::new(|| {
                let count = Tokens::new(black_box(pointer)).map(Iterator::count);
                assert_eq!(count, Ok(7));
            }),
        ),
        (
            "encode-plain-10",
            Box::new(|| {
                let written = encode_token_to_slice(black_box("components"), &mut encoded);
                assert_eq!(written, Ok(10));
            }),
        ),
        (
            "decode-escaped-4",
            Box::new(|| {
                let written = decode_token_to_slice(black_box("a~1b"), &mut decoded);
                assert_eq!(written, Ok(3));
            }),
        ),
    ];
    for (operation, work) in &mut operations {
        let mut calls: u32 = 1;
        loop {
            let start = Instant::now();
            for _ in 0..calls {
                work();
            }
            if start.elapsed().as_secs_f64() * 1e9 >= 2e6 {
                break;
            }
            calls *= 2;
        }
        let mut times = [0.0; 11];
        for time in &mut times {
            let start = Instant::now();
            for _ in 0..calls {
                work();
            }
            *time = start.elapsed().as_secs_f64() * 1e9 / f64::from(calls);
        }
        times.sort_by(f64::total_cmp);
        writeln!(
            out,
            "{operation} {calls} {:.2} {:.2} {:.2}",
            times[5], times[0], times[10]
        )?;
    }
    Ok(())
}
