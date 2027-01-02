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

/// Prints one row.
#[expect(
    clippy::disallowed_methods,
    reason = "the table is this benchmark's result on standard output"
)]
fn row(name: &str, input: &[u8], operation: &dyn Fn(&[u8]) -> u32) -> io::Result<()> {
    let cells = LENGTHS.map(|len| cell(&input[..len], operation));
    writeln!(io::stdout(), "| {name} | {} |", cells.join(" | "))
}

#[expect(
    clippy::disallowed_methods,
    reason = "the table is this benchmark's result on standard output"
)]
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
    let message = &input[..8192];
    let fragmented = |data: &[u8]| {
        let mut crc = Crc32::new();
        for chunk in data.chunks(17) {
            crc.update(chunk);
        }
        crc.finalize()
    };
    let parts: Vec<_> = message.chunks(256).map(Crc32::checksum).collect();
    let combine = |_: &[u8]| {
        black_box(&parts)
            .iter()
            .fold(0, |left, &right| Crc32::combine(left, right, 256))
    };
    let join = thin_rust_crc32::Crc32Combiner::new(256);
    let prepared = |_: &[u8]| {
        black_box(&parts)
            .iter()
            .fold(0, |left, &right| join.combine(left, right))
    };
    let expected = Crc32::checksum(message);
    assert_eq!(prepared(message), expected);
    assert_eq!(fragmented(message), expected);
    assert_eq!(combine(message), expected);
    row("checksum", &input, &Crc32::checksum)?;
    row("one update", &input, &|data| {
        let mut crc = Crc32::new();
        crc.update(data);
        crc.finalize()
    })?;
    writeln!(
        io::stdout(),
        "\n8192 bytes in fragments of 17: {} ns",
        cell(message, &fragmented)
    )?;
    writeln!(
        io::stdout(),
        "32 checksums of 256 bytes: {} ns",
        cell(message, &combine)
    )?;
    writeln!(
        io::stdout(),
        "32 prepared joins: {} ns",
        cell(message, &prepared)
    )?;
    writeln!(
        io::stdout(),
        "prepare 256 bytes: {} ns",
        cell(message, &|_| {
            black_box(thin_rust_crc32::Crc32Combiner::new(black_box(256)));
            0
        })
    )
}
