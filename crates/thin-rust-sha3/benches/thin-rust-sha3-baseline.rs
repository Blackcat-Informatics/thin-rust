// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Time the four hash functions and the two extendable-output functions.
//!
//! Prints one row for each operation and size: the median, the least and the
//! greatest time of one call over 25 batches, and the bytes per second at the
//! median. A digest row hashes a message of that size, and a streamed row the
//! same message through a hasher in one piece. An output row reads that many
//! bytes from a finalized reader, in calls of the width that the row names,
//! and includes the clone of the reader.

#![forbid(unsafe_code)]

use std::hint::black_box;
use std::io::{self, Write as _};
use std::time::{Duration, Instant};

use thin_rust_sha3::{Sha3_224, Sha3_256, Sha3_384, Sha3_512, Shake, Shake128, Shake256};

const LENGTHS: [u32; 5] = [32, 136, 1024, 8192, 1 << 20];
const OUTPUT: usize = 3072;

#[expect(
    clippy::disallowed_methods,
    reason = "the table is this benchmark's result on standard output"
)]
fn row(name: &str, bytes: u32, mut work: impl FnMut()) -> io::Result<()> {
    let mut calls = 1_u32;
    let mut times = [0.0; 25];
    let mut warm = false;
    while !warm {
        let start = Instant::now();
        (0..calls).for_each(|_| work());
        warm = start.elapsed() >= Duration::from_millis(4) || calls > u32::MAX / 2;
        if !warm {
            calls *= 2;
        }
    }
    for time in &mut times {
        let start = Instant::now();
        (0..calls).for_each(|_| work());
        *time = start.elapsed().as_secs_f64() * 1e9 / f64::from(calls);
    }
    times.sort_by(f64::total_cmp);
    writeln!(
        io::stdout(),
        "{name:<28} {bytes:>8} {:>12.1} {:>12.1} {:>12.1} {:>8.3}",
        times[12],
        times[0],
        times[24],
        f64::from(bytes) / times[12]
    )
}

fn output<const SECURITY: usize, const WIDTH: usize>() -> io::Result<()> {
    let mut sponge = Shake::<SECURITY>::new();
    sponge.update(&[0x5a; 34]);
    let start = sponge.finalize();
    let mut out = [0; OUTPUT];
    let name = format!("shake{SECURITY} output by {WIDTH}");
    row(&name, 3072, || {
        let mut reader = black_box(&start).clone();
        for part in out.chunks_mut(black_box(WIDTH)) {
            reader.squeeze(part);
        }
        black_box(&out);
    })
}

#[expect(
    clippy::disallowed_methods,
    reason = "the table is this benchmark's result on standard output"
)]
fn main() -> io::Result<()> {
    writeln!(
        io::stdout(),
        "{:<28} {:>8} {:>12} {:>12} {:>12} {:>8}",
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
        macro_rules! width {
            ($hasher:ident) => {
                row(concat!(stringify!($hasher), " digest"), len, || {
                    black_box($hasher::digest(black_box(input)));
                })?;
                row(concat!(stringify!($hasher), " streamed"), len, || {
                    let mut hasher = $hasher::new();
                    hasher.update(black_box(input));
                    black_box(hasher.finalize());
                })?;
            };
        }
        width!(Sha3_224);
        width!(Sha3_256);
        let mut reused = Sha3_256::new();
        reused.update(input);
        assert_eq!(reused.finalize_reset(), Sha3_256::digest(input));
        row("Sha3_256 reset", len, || {
            reused.update(black_box(input));
            black_box(reused.finalize_reset());
        })?;
        width!(Sha3_384);
        width!(Sha3_512);
        macro_rules! sponge {
            ($sponge:ident) => {
                let mut out = [0; 32];
                row(concat!(stringify!($sponge), " digest"), len, || {
                    $sponge::digest(black_box(input), &mut out);
                    black_box(&out);
                })?;
            };
        }
        sponge!(Shake128);
        sponge!(Shake256);
    }
    output::<256, 1>()?;
    output::<128, 3>()?;
    output::<256, 8>()?;
    output::<256, 128>()?;
    output::<128, 3072>()?;
    output::<256, 3072>()
}
