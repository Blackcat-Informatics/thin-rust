// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Time each path and the public calls.
//!
//! Prints a Markdown table with a row for each operation and a column for each
//! input length. A cell holds the median nanoseconds of one call, with the
//! least and the greatest of the batches in brackets. The row `fastest path`
//! names the path with the least median at each length. The order of
//! [`Crc32Backend::ALL`] follows from it.

#![forbid(unsafe_code)]

use std::hint::black_box;
use std::io::{self, Write as _};
use std::time::Instant;

use thin_rust_crc32::{Crc32, Crc32Backend};

const BATCHES: usize = 25;
/// The least time of a batch.
const BATCH_NANOSECONDS: f64 = 4e6;
/// One below, at and one above the length of each step, and longer ones.
const LENGTHS: [usize; 22] = [
    1,
    7,
    8,
    9,
    15,
    16,
    17,
    31,
    32,
    33,
    48,
    63,
    64,
    65,
    127,
    128,
    255,
    256,
    257,
    1024,
    8192,
    1 << 20,
];

/// One cell: how long `operation` takes over `data`, and the median alone.
fn cell(data: &[u8], operation: &dyn Fn(&[u8]) -> u32) -> (f64, String) {
    let batch = |calls: u32| {
        let start = Instant::now();
        for _ in 0..calls {
            black_box(operation(black_box(data)));
        }
        start.elapsed().as_secs_f64() * 1e9
    };
    let mut calls = 1;
    while batch(calls) < BATCH_NANOSECONDS {
        calls *= 2;
    }
    let mut each: Vec<f64> = (0..BATCHES)
        .map(|_| batch(calls) / f64::from(calls))
        .collect();
    each.sort_by(f64::total_cmp);
    let (median, least, greatest) = (each[BATCHES / 2], each[0], each[BATCHES - 1]);
    (median, format!("{median:.1} ({least:.1} to {greatest:.1})"))
}

/// Prints one row and returns its medians.
fn row(
    name: &str,
    input: &[u8],
    operation: &dyn Fn(&[u8]) -> u32,
) -> io::Result<[f64; LENGTHS.len()]> {
    let cells = LENGTHS.map(|len| cell(&input[..len], operation));
    let texts: Vec<&str> = cells.iter().map(|(_, text)| text.as_str()).collect();
    writeln!(io::stdout(), "| {name} | {} |", texts.join(" | "))?;
    Ok(cells.map(|(median, _)| median))
}

fn main() -> io::Result<()> {
    let input: Vec<u8> = (0..=u8::MAX).cycle().take(1 << 20).collect();
    let lengths = LENGTHS.map(|len| format!(" {len} bytes |")).concat();
    writeln!(io::stdout(), "| Operation |{lengths}")?;
    writeln!(io::stdout(), "| --- |{}", " --- |".repeat(LENGTHS.len()))?;
    let mut fastest = [(f64::INFINITY, ""); LENGTHS.len()];
    for path in Crc32Backend::all_available() {
        let medians = row(path.name(), &input, &|data| {
            path.checksum(data).unwrap_or_default()
        })?;
        for (best, median) in fastest.iter_mut().zip(medians) {
            if median < best.0 {
                *best = (median, path.name());
            }
        }
    }
    let names = fastest.map(|(_, name)| name).join(" | ");
    writeln!(io::stdout(), "| fastest path | {names} |")?;
    row("checksum", &input, &Crc32::checksum)?;
    row("one update", &input, &|data| {
        let mut crc = Crc32::new();
        crc.update(data);
        crc.finalize()
    })?;
    Ok(())
}
