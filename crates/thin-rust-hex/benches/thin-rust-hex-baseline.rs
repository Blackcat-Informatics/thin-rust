// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Time each encoding path, the public encoders and the decoders.
//!
//! Prints one row for each operation and input length: the median, the least
//! and the greatest time of one call over the batches, and the input bytes per
//! second at the median. The `validated` row adds to `encode_to_slice` the
//! UTF-8 check that a form without unsafe code makes on the digits. The
//! `appended` row builds with `encode_into` the value that `encode` returns.

#![forbid(unsafe_code)]

use std::fmt::Write as _;
use std::hint::black_box;
use std::io::{self, Write as _};
use std::time::{Duration, Instant};

use thin_rust_hex::{
    HexBackend, Lower, decode, decode_32, decode_to_slice, encode, encode_into, encode_to_slice,
};

const BATCHES: usize = 25;
const BATCH: Duration = Duration::from_millis(4);
const LENGTHS: [usize; 7] = [8, 32, 33, 64, 256, 4096, 1 << 20];

fn time(calls: u32, work: &mut dyn FnMut()) -> Duration {
    let start = Instant::now();
    for _ in 0..calls {
        work();
    }
    start.elapsed()
}

/// Warms up, sizes a batch to take at least [`BATCH`] and reports one row.
#[expect(
    clippy::disallowed_methods,
    reason = "the table is this benchmark's result on standard output"
)]
fn report(name: &str, len: usize, mut work: impl FnMut()) -> io::Result<()> {
    let mut calls = 1;
    while time(calls, &mut work) < BATCH {
        calls *= 2;
    }
    let mut batches = [0.0; BATCHES];
    for batch in &mut batches {
        *batch = time(calls, &mut work).as_secs_f64() * 1e9 / f64::from(calls);
    }
    batches.sort_by(f64::total_cmp);
    let [least, median, greatest] = [batches[0], batches[BATCHES / 2], batches[BATCHES - 1]];
    let rate = f64::from(u32::try_from(len).unwrap_or(u32::MAX)) / median;
    writeln!(
        io::stdout(),
        "{name:<24} {len:>8} {median:>12.2} {least:>12.2} {greatest:>12.2} {rate:>8.2}"
    )
}

#[expect(
    clippy::disallowed_methods,
    reason = "the table is this benchmark's result on standard output"
)]
fn main() -> io::Result<()> {
    writeln!(
        io::stdout(),
        "{:<24} {:>8} {:>12} {:>12} {:>12} {:>8}",
        "operation",
        "bytes",
        "median ns",
        "least ns",
        "greatest ns",
        "GB/s"
    )?;
    for len in LENGTHS {
        let input: Vec<u8> = (0..=u8::MAX).cycle().take(len).collect();
        let digits = encode(&input);
        let mut out = vec![0; 2 * len];
        let mut bytes = vec![0; len];
        let mut text = String::with_capacity(2 * len);
        for backend in HexBackend::all_available() {
            report(backend.name(), len, || {
                black_box(backend.encode(black_box(&input), black_box(&mut out)));
            })?;
        }
        report("encode_to_slice", len, || {
            black_box(encode_to_slice(black_box(&input), black_box(&mut out)).is_ok());
        })?;
        report("validated", len, || {
            let written = encode_to_slice(black_box(&input), black_box(&mut out)).map(str::len);
            black_box(written.is_ok() && core::str::from_utf8(black_box(&out)).is_ok());
        })?;
        report("encode", len, || {
            black_box(encode(black_box(&input)));
        })?;
        report("appended", len, || {
            let mut owned = String::new();
            encode_into(black_box(&input), &mut owned);
            black_box(owned);
        })?;
        report("Lower", len, || {
            text.clear();
            black_box(write!(text, "{}", Lower(black_box(&input))).is_ok());
        })?;
        report("decode_to_slice", len, || {
            black_box(decode_to_slice(black_box(&digits), black_box(&mut bytes)).is_ok());
        })?;
        report("decode", len, || {
            let _ = black_box(decode(black_box(&digits)));
        })?;
        if len == 32 {
            report("decode_32", len, || {
                black_box(decode_32(black_box(&digits)));
            })?;
        }
    }
    Ok(())
}
