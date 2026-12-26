// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Time each path of BLAKE3.
//!
//! Prints one row for each operation and size: the median, the least and the
//! greatest time of one call over the batches of calls, and the bytes per
//! second at the median. The rows of a path name hash at once. The other rows
//! run on the selected path: `Hasher` and `RecordHasher` take the message in
//! one piece, and `output` rows count bytes of output. A `batch` row names the
//! number of messages, and the bytes are those of all messages.

#![forbid(unsafe_code)]

use std::hint::black_box;
use std::io::{self, Write as _};
use std::time::{Duration, Instant};

use thin_rust_blake3::{Blake3Backend, Hash, Hasher, RecordHasher, hash, hash_batch, keyed_hash};

const BATCHES: usize = 25;
const BATCH: Duration = Duration::from_millis(4);
const LENGTHS: [u32; 11] = [
    64,
    256,
    1024,
    1025,
    2048,
    4096,
    8192,
    16_384,
    65_536,
    1 << 20,
    16 << 20,
];

/// The nanoseconds of one call in each batch, in rising order. The batches
/// are of the first size, found by doubling, that takes [`BATCH`].
fn samples(work: &mut dyn FnMut()) -> Vec<f64> {
    let mut calls = 1_u32;
    let mut each = Vec::with_capacity(BATCHES);
    while each.len() < BATCHES {
        let start = Instant::now();
        for _ in 0..calls {
            work();
        }
        let took = start.elapsed();
        if each.is_empty() && took < BATCH && calls < 1 << 30 {
            calls *= 2;
        } else {
            each.push(took.as_secs_f64() * 1e9 / f64::from(calls));
        }
    }
    each.sort_by(f64::total_cmp);
    each
}

fn report(name: &str, bytes: u32, mut work: impl FnMut()) -> io::Result<()> {
    let each = samples(&mut work);
    let [median, least, greatest] = [BATCHES / 2, 0, BATCHES - 1].map(|at| each[at]);
    let rate = f64::from(bytes) / median;
    let row = format!("{name:<32} {bytes:>8} {median:>12.1} {least:>12.1} {greatest:>12.1}");
    writeln!(io::stdout(), "{row} {rate:>8.2}")
}

fn messages(message: &[u8]) -> io::Result<()> {
    for len in LENGTHS {
        let input = &message[..len as usize];
        for path in Blake3Backend::all_available() {
            report(path.name(), len, || {
                black_box(path.hash(black_box(input)));
            })?;
        }
        report("hash", len, || {
            black_box(hash(black_box(input)));
        })?;
        report("keyed_hash", len, || {
            black_box(keyed_hash(black_box(&[7; 32]), black_box(input)));
        })?;
        report("Hasher", len, || {
            let mut hasher = Hasher::new();
            hasher.update(black_box(input));
            black_box(hasher.finalize());
        })?;
        report("RecordHasher", len, || {
            let mut hasher = RecordHasher::new();
            hasher.update(black_box(input));
            black_box(hasher.finalize());
        })?;
    }
    Ok(())
}

fn output() -> io::Result<()> {
    let mut out = vec![0; 1 << 20];
    for len in [64, 128, 256, 1024, 65_536, 1 << 20] {
        let out = &mut out[..len as usize];
        for path in Blake3Backend::all_available() {
            let Some(mut hasher) = path.streaming::<1024>() else {
                continue;
            };
            let mut reader = hasher.update(b"abc").finalize_xof();
            report(&format!("output {}", path.name()), len, || {
                reader.set_position(0);
                reader.fill(black_box(&mut *out));
            })?;
        }
    }
    Ok(())
}

fn batches(message: &[u8]) -> io::Result<()> {
    for len in [32_u32, 200, 1024, 4096] {
        for count in [1_u32, 2, 3, 4, 8, 16] {
            let inputs = vec![&message[..len as usize]; count as usize];
            let mut out = vec![Hash::ZERO; count as usize];
            for path in Blake3Backend::all_available() {
                report(
                    &format!("batch of {count} {}", path.name()),
                    count * len,
                    || {
                        black_box(path.hash_batch(black_box(&inputs), &mut out));
                    },
                )?;
            }
            report(&format!("batch of {count} hash_batch"), count * len, || {
                black_box(hash_batch(black_box(&inputs), &mut out)).ok();
            })?;
        }
    }
    Ok(())
}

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
    let message: Vec<u8> = (0..=u8::MAX).cycle().take(16 << 20).collect();
    messages(&message)?;
    output()?;
    batches(&message)
}
