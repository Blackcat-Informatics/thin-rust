// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Measure first matches near the start, at the end and absent.

#![forbid(unsafe_code)]

use std::hint::black_box;
use std::io::{self, Write as _};
use std::time::Instant;

use thin_rust_byte_search::{find_byte, find_byte2};

fn elapsed(input: &[u8], calls: u32, find: &impl Fn(&[u8]) -> Option<usize>) -> f64 {
    let start = Instant::now();
    for _ in 0..calls {
        black_box(find(black_box(input)));
    }
    start.elapsed().as_secs_f64() * 1e9
}

fn measure(
    out: &mut impl io::Write,
    operation: &str,
    find: impl Fn(&[u8]) -> Option<usize>,
) -> io::Result<()> {
    let mut storage = vec![b'x'; 65537];
    for len in [16, 32, 256, 4193, 65536] {
        let input = &mut storage[1..=len];
        for (case, expected) in [
            ("early", Some(3)),
            ("late", Some(len - 1)),
            ("absent", None),
        ] {
            if let Some(offset) = expected {
                input[offset] = b'\n';
            }
            assert_eq!(find(input), expected);
            let mut calls = 1;
            while elapsed(input, calls, &find) < 2e6 {
                calls *= 2;
            }
            let mut times = [0.0; 11];
            for time in &mut times {
                *time = elapsed(input, calls, &find) / f64::from(calls);
            }
            times.sort_by(f64::total_cmp);
            writeln!(
                out,
                "{operation} {len} {case} {calls} {:.2} {:.2} {:.2} {times:.2?}",
                times[5], times[0], times[10]
            )?;
            if let Some(offset) = expected {
                input[offset] = b'x';
            }
        }
    }
    Ok(())
}

#[expect(
    clippy::disallowed_methods,
    reason = "the table is this benchmark's result on standard output"
)]
fn main() -> io::Result<()> {
    let mut out = io::stdout().lock();
    writeln!(
        out,
        "operation bytes match calls median_ns min_ns max_ns sorted_ns"
    )?;
    measure(&mut out, "one", |input| find_byte(input, black_box(b'\n')))?;
    measure(&mut out, "two-or-below", |input| {
        thin_rust_byte_search::find_byte2_or_below(input, b'"', b'\\', 32)
    })?;
    measure(&mut out, "two", |input| {
        let (first, second) = black_box((b'\r', b'\n'));
        find_byte2(input, first, second)
    })
}
