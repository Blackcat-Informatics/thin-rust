// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Time each path of SHA-256, SHA-512 and the SHA-256 batch.
//!
//! Prints one row for each operation and size: the median, the least and the
//! greatest time of one call over the batches of calls, and the message bytes
//! per second at the median. The `streamed` rows hash the same message through
//! a hasher in one piece. A `batch` row names the number of messages and times
//! filling and emptying the batch.

#![forbid(unsafe_code)]

use std::hint::black_box;
use std::io::{self, Write as _};
use std::time::{Duration, Instant};

use thin_rust_sha2::{
    Sha256, Sha256Backend, Sha256Batch, Sha256BatchBackend, Sha512, Sha512Backend,
};

const BATCHES: usize = 25;
const BATCH: Duration = Duration::from_millis(4);
const LENGTHS: [u32; 6] = [32, 64, 256, 1024, 8192, 1 << 20];

/// The nanoseconds of one call in each batch, in rising order. The batches
/// are of the first size, found by doubling, that takes [`BATCH`].
fn samples(work: &mut dyn FnMut()) -> [f64; BATCHES] {
    let mut batch = |calls: u32| {
        let start = Instant::now();
        (0..calls).for_each(|_| work());
        start.elapsed()
    };
    let calls = (0..u32::BITS)
        .map(|power| 1 << power)
        .find(|&calls| batch(calls) >= BATCH)
        .unwrap_or(u32::MAX);
    let mut each = [0; BATCHES].map(|_: u8| batch(calls).as_secs_f64() * 1e9 / f64::from(calls));
    each.sort_by(f64::total_cmp);
    each
}

#[expect(
    clippy::disallowed_methods,
    reason = "the table is this benchmark's result on standard output"
)]
fn report(name: &str, bytes: u32, mut work: impl FnMut()) -> io::Result<()> {
    let each = samples(&mut work);
    let median = each[BATCHES / 2];
    writeln!(
        io::stdout(),
        "{name:<32} {bytes:>8} {median:>12.1} {:>12.1} {:>12.1} {:>8.2}",
        each[0],
        each[BATCHES - 1],
        f64::from(bytes) / median
    )
}

#[expect(
    clippy::disallowed_methods,
    reason = "the table is this benchmark's result on standard output"
)]
fn main() -> io::Result<()> {
    writeln!(
        io::stdout(),
        "{:<32} {:>8} {:>12} {:>12} {:>12} {:>8}",
        "operation",
        "bytes",
        "median ns",
        "least ns",
        "greatest ns",
        "GB/s"
    )?;
    let message: Vec<u8> = (0..=u8::MAX).cycle().take(1 << 20).collect();
    for len in LENGTHS {
        let input = &message[..len as usize];
        macro_rules! family {
            ($label:literal, $hasher:ident, $backend:ident) => {
                for path in $backend::all_available() {
                    report(&format!("{} {}", $label, path.name()), len, || {
                        black_box($hasher::digest_with_backend(path, black_box(input)));
                    })?;
                }
                report(concat!($label, " digest"), len, || {
                    black_box($hasher::digest(black_box(input)));
                })?;
                report(concat!($label, " streamed"), len, || {
                    let mut hasher = $hasher::new();
                    hasher.update(black_box(input));
                    black_box(hasher.finalize());
                })?;
            };
        }
        family!("sha256", Sha256, Sha256Backend);
        family!("sha512", Sha512, Sha512Backend);
    }
    let lengths = [
        0_u32, 7, 32, 55, 56, 63, 64, 65, 96, 119, 120, 128, 255, 256, 503, 512,
    ];
    let inputs = lengths.map(|n| &message[..n as usize]);
    let bytes = lengths.iter().sum();
    let mut out = [[0; 32]; 16];
    assert_eq!(Sha256::digest_many(&inputs, &mut out), Ok(inputs.len()));
    assert_eq!(out, inputs.map(Sha256::digest));
    report("mixed single", bytes, || {
        black_box(black_box(inputs).map(Sha256::digest));
    })?;
    report("mixed digest_many", bytes, || {
        let count = Sha256::digest_many(black_box(&inputs), black_box(&mut out));
        assert_eq!(count, Ok(inputs.len()));
    })?;
    // One, two and eight blocks with the padding.
    for len in [55, 119, 503] {
        let input = &message[..len as usize];
        for count in [1_u32, 2, 3, 4, 5, 6, 7, 8, 12, 16] {
            let mut batch = Sha256Batch::new();
            let mut row = |name: &str, drain: &mut dyn FnMut(&mut Sha256Batch)| {
                report(&format!("batch of {count} {name}"), count * len, || {
                    for _ in 0..count {
                        black_box(batch.push([black_box(input)])).ok();
                    }
                    drain(&mut batch);
                })
            };
            for path in Sha256BatchBackend::all_available() {
                row(path.name(), &mut |batch| {
                    black_box(batch.finish_reset_with_backend(path));
                })?;
            }
            row("finish_reset", &mut |batch| {
                black_box(batch.finish_reset());
            })?;
        }
    }
    Ok(())
}
