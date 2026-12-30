// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Scan a repeated record with a quoted delimiter and a doubled quote.

#![forbid(unsafe_code)]

use std::{hint::black_box, time::Instant};
use thin_rust_delimited::{
    Dialect, Error, FragmentReader, Limits, Reader, StreamReader, VisitError, Width,
};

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

fn stream(input: &[u8], chunk: usize, space: &mut [u8]) -> Result<usize, Error> {
    let mut reader = StreamReader::new(Dialect::CSV, Limits::UNBOUNDED, Width::Any, space)?;
    let mut count = 0;
    let mut visit = |field: thin_rust_delimited::Field<'_>| {
        let mut scratch = [0; 16];
        let text = field.decode(&mut scratch).ok().flatten();
        count += black_box(text).map_or(0, str::len);
    };
    for part in input.chunks(chunk) {
        reader.feed(part, &mut visit)?;
    }
    reader.finish(&mut visit)?;
    Ok(count)
}

fn fragments(input: &[u8], chunk: usize) -> Result<usize, VisitError<Error>> {
    let mut reader = FragmentReader::new(Dialect::CSV, Limits::UNBOUNDED, Width::Any)?;
    let mut count = 0;
    let mut visit = |part: thin_rust_delimited::Fragment<'_>| {
        count += black_box(part.text()).len();
        Ok(())
    };
    for part in input.chunks(chunk) {
        reader.feed(part, &mut visit)?;
    }
    reader.finish(&mut visit)?;
    Ok(count)
}

/// Compare whole and split fields on short rows and on four fields of 1 MiB.
#[expect(
    clippy::print_stdout,
    reason = "The benchmark reports the median and range of its batches."
)]
fn compare() -> Result<(), VisitError<Error>> {
    const LONG: usize = 1 << 20;
    let plain = [vec![b'x'; LONG], b"\n".to_vec()].concat().repeat(4);
    let quoted = [b"\"".to_vec(), vec![b'x'; LONG], b"\"\n".to_vec()]
        .concat()
        .repeat(4);
    let short = b"region,17,\"a,b\",\"a\"\"b\"\r\n".repeat(40_000);
    let mut space = vec![0; LONG + 2];
    for (name, input, expected) in [
        ("short rows", &short, 40_000 * 14),
        ("long quoted", &quoted, 4 * LONG),
        ("long bare", &plain, 4 * LONG),
    ] {
        for chunk in [64, 4096, 65_536] {
            let mut samples = [[0; 15]; 3];
            for batch in 0..=15 {
                for turn in 0..3 {
                    let path = (batch + turn) % 3;
                    let start = Instant::now();
                    let count = match path {
                        0 => read(black_box(input))?,
                        1 => stream(black_box(input), chunk, &mut space)?,
                        _ => fragments(black_box(input), chunk)?,
                    };
                    let time = start.elapsed().as_nanos();
                    assert_eq!(count, expected);
                    // The first batch warms up.
                    if batch > 0 {
                        samples[path][batch - 1] = time;
                    }
                }
            }
            for (path, times) in ["slice", "stream", "fragments"].iter().zip(&mut samples) {
                println!("{name}, chunks of {chunk}, {path} samples: {times:?}");
                times.sort_unstable();
                println!(
                    "{name}, chunks of {chunk}, {path}: median {} ns, range {} to {} ns",
                    times[7], times[0], times[14]
                );
            }
        }
    }
    Ok(())
}

#[expect(
    clippy::print_stdout,
    reason = "The benchmark reports raw batch times and their median."
)]
fn main() -> Result<(), VisitError<Error>> {
    const COPIES: usize = 4096;
    const RUNS: usize = 32;
    compare()?;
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
