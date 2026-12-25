// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Time each path and the public calls.
//!
//! Prints a Markdown table with a row for each operation and a column for each
//! input length. A cell holds the median nanoseconds of one call, with the
//! least and the greatest of the batches in brackets.

#![forbid(unsafe_code)]

use std::hint::black_box;
use std::io::{self, Write as _};
use std::time::Instant;

use thin_rust_crc32::{Crc32, Crc32Backend};

const BATCHES: usize = 25;
/// The least time of a batch.
const BATCH_NANOSECONDS: f64 = 4e6;
const LENGTHS: [usize; 9] = [16, 32, 64, 128, 256, 1024, 8192, 65_536, 1 << 20];

/// One cell: how long `operation` takes over `data`.
fn cell(data: &[u8], operation: &dyn Fn(&[u8]) -> u32) -> String {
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
    format!("{median:.1} ({least:.1} to {greatest:.1})")
}

fn row(name: &str, input: &[u8], operation: &dyn Fn(&[u8]) -> u32) -> io::Result<()> {
    let cells = LENGTHS
        .map(|len| format!(" {} |", cell(&input[..len], operation)))
        .concat();
    writeln!(io::stdout(), "| {name} |{cells}")
}

fn main() -> io::Result<()> {
    let input: Vec<u8> = (0..=u8::MAX).cycle().take(1 << 20).collect();
    let lengths = LENGTHS.map(|len| format!(" {len} bytes |")).concat();
    writeln!(io::stdout(), "| Operation |{lengths}")?;
    writeln!(io::stdout(), "| --- |{}", " --- |".repeat(LENGTHS.len()))?;
    for path in Crc32Backend::all_available() {
        row(path.name(), &input, &|data| {
            path.checksum(data).unwrap_or_default()
        })?;
    }
    row("checksum", &input, &Crc32::checksum)?;
    row("one update", &input, &|data| {
        let mut crc = Crc32::new();
        crc.update(data);
        crc.finalize()
    })
}
