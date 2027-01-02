// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Time FNV-1a on texts from one byte to one KiB, and on 1 MiB.
//!
//! Prints one line for each length: the median, the least and the greatest
//! time of one call in nanoseconds over 25 batches of at least 4 ms.

#![forbid(unsafe_code)]

use std::hint::black_box;
use std::io::{self, Write as _};
use std::time::Instant;

use thin_rust_fnv::fnv1a64;

/// The nanoseconds that `calls` calls on `text` take.
fn elapsed(text: &[u8], calls: u32) -> f64 {
    let start = Instant::now();
    for _ in 0..calls {
        black_box(fnv1a64(black_box(text)));
    }
    start.elapsed().as_secs_f64() * 1e9
}

#[expect(
    clippy::disallowed_methods,
    reason = "the table is this benchmark's result on standard output"
)]
fn main() -> io::Result<()> {
    let text = vec![b'x'; 1 << 20];
    let mut out = io::stdout().lock();
    writeln!(out, "   bytes      median       least    greatest")?;
    for length in [1, 4, 8, 16, 32, 64, 256, 1024, 1 << 20] {
        let text = &text[..length];
        let mut calls = 1;
        while elapsed(text, calls) < 4e6 {
            calls *= 2;
        }
        let mut each: Vec<f64> = std::iter::repeat_with(|| elapsed(text, calls) / f64::from(calls))
            .take(25)
            .collect();
        each.sort_by(f64::total_cmp);
        writeln!(
            out,
            "{length:>8} {:>11.2} {:>11.2} {:>11.2}",
            each[12], each[0], each[24]
        )?;
    }
    Ok(())
}
