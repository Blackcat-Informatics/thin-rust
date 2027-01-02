// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Measure the divisor of bit strides, of 64-bit pairs and of 128-bit pairs.

#![forbid(unsafe_code)]

use std::hint::black_box;
use std::io::{self, Write as _};
use std::time::Instant;

use thin_rust_gcd::gcd;

/// Pairs in each set, and passes over a set in one batch.
const PAIRS: u32 = 4096;
const PASSES: u32 = 20;

#[expect(
    clippy::disallowed_methods,
    reason = "the table is this benchmark's result on standard output"
)]
fn main() -> io::Result<()> {
    let mut state = 0x9e37_79b9_7f4a_7c15_u64;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    // Strides of whole bytes, at most 4,096 bits, as record layouts have them.
    let strides: Vec<(u128, u128)> = (0..PAIRS)
        .map(|_| {
            let mut stride = || u128::from(8 * (1 + next() % 512));
            (stride(), stride())
        })
        .collect();
    let narrow: Vec<(u128, u128)> = (0..PAIRS)
        .map(|_| (u128::from(next()), u128::from(next())))
        .collect();
    let wide: Vec<(u128, u128)> = (0..PAIRS)
        .map(|_| {
            let mut word = || (u128::from(next()) << 64) | u128::from(next());
            (word(), word())
        })
        .collect();

    let mut out = io::stdout().lock();
    writeln!(
        out,
        "set calls median_ns min_ns max_ns, then each batch in ascending order"
    )?;
    for (name, pairs) in [("strides", strides), ("64-bit", narrow), ("128-bit", wide)] {
        assert!(
            pairs
                .iter()
                .all(|&(a, b)| a % gcd(a, b) == 0 && b % gcd(a, b) == 0)
        );
        let mut times = [0.0; 11];
        // The first batch warms up and is not recorded.
        for batch in 0..=times.len() {
            let start = Instant::now();
            for _ in 0..PASSES {
                for &(a, b) in &pairs {
                    black_box(gcd(black_box(a), black_box(b)));
                }
            }
            let each = start.elapsed().as_secs_f64() * 1e9 / f64::from(PASSES * PAIRS);
            if batch > 0 {
                times[batch - 1] = each;
            }
        }
        times.sort_by(f64::total_cmp);
        write!(
            out,
            "{name} {} {:.2} {:.2} {:.2}",
            PASSES * PAIRS,
            times[5],
            times[0],
            times[10]
        )?;
        for time in times {
            write!(out, " {time:.2}")?;
        }
        writeln!(out)?;
    }
    Ok(())
}
