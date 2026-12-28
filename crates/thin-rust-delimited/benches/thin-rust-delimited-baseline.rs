// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Scan a repeated record with a quoted delimiter and a doubled quote.

#![forbid(unsafe_code)]

use std::{hint::black_box, time::Instant};
use thin_rust_delimited::{Dialect, Error, Limits, Reader, Width};

fn read(input: &[u8]) -> Result<usize, Error> {
    let mut reader = Reader::new(input, Dialect::CSV, Limits::UNBOUNDED, Width::First)?;
    let mut count = 0;
    let mut space = [0; 16];
    while let Some(field) = reader.next_field()? {
        if let Some(text) = field.decode(&mut space)? {
            count += black_box(text).len();
        }
    }
    Ok(count)
}

#[expect(
    clippy::print_stdout,
    reason = "The benchmark reports raw batch times and their median."
)]
fn main() -> Result<(), Error> {
    const COPIES: usize = 4096;
    const RUNS: usize = 32;
    let input = b"region,17,\"a,b\",\"a\"\"b\"\r\n".repeat(COPIES);
    let expected = COPIES * (6 + 2 + 3 + 3);
    for _ in 0..RUNS {
        assert_eq!(read(black_box(&input))?, expected);
    }
    let mut samples = [0; 15];
    for time in &mut samples {
        let start = Instant::now();
        let mut sum = 0;
        for _ in 0..RUNS {
            sum += black_box(read(black_box(&input))?);
        }
        *time = start.elapsed().as_nanos();
        assert_eq!(sum, expected * RUNS);
    }
    println!(
        "{} bytes per batch, times in ns {samples:?}",
        input.len() * RUNS
    );
    samples.sort_unstable();
    println!(
        "median {} ns, range {} to {} ns",
        samples[7], samples[0], samples[14]
    );
    Ok(())
}
