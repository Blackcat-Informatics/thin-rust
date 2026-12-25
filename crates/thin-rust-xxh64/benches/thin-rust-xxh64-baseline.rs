// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Time `XXH64` at once and in parts.
//!
//! Prints one row for each operation and length: the median, the least and the
//! greatest time of one call in nanoseconds, and the bytes per nanosecond at
//! the median. A `parts of` row streams the same bytes in parts of that size.

#![forbid(unsafe_code)]

use std::hint::black_box;
use std::io::{self, Write as _};
use std::time::{Duration, Instant};

use thin_rust_xxh64::{Xxh64, hash};

const LENGTHS: [u32; 8] = [8, 31, 32, 64, 256, 1024, 8192, 1 << 20];

/// Times 25 batches of at least 4 ms each and prints their row.
fn row(name: &str, bytes: u32, work: impl Fn() -> u64) -> io::Result<()> {
    let batch = |calls: u32| {
        let start = Instant::now();
        for _ in 0..calls {
            black_box(work());
        }
        start.elapsed()
    };
    let mut calls = 64;
    while batch(calls) < Duration::from_millis(4) {
        calls *= 2;
    }
    let mut times: Vec<f64> = (0..25)
        .map(|_| batch(calls).as_secs_f64() * 1e9 / f64::from(calls))
        .collect();
    times.sort_by(f64::total_cmp);
    let (median, rate) = (times[12], f64::from(bytes) / times[12]);
    let (least, greatest) = (times[0], times[24]);
    writeln!(
        io::stdout(),
        "{name:<16} {bytes:>8} {median:>11.2} {least:>11.2} {greatest:>11.2} {rate:>7.2}"
    )
}

fn main() -> io::Result<()> {
    let input: Vec<u8> = (0..=u8::MAX).cycle().take(1 << 20).collect();
    for bytes in LENGTHS {
        let input = &input[..bytes as usize];
        row("hash", bytes, || hash(0, black_box(input)))?;
        for size in [17, 4096] {
            if input.len() < size {
                continue;
            }
            row(&format!("parts of {size}"), bytes, || {
                let mut state = Xxh64::new();
                for part in black_box(input).chunks(size) {
                    state.update(part);
                }
                state.finish()
            })?;
        }
    }
    Ok(())
}
