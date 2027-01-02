// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Time the same work in order, on a scoped pool and on a pool of standing threads.
//!
//! The scoped pool holds no unsafe code, so its column against the last one is what the
//! kernel module gains. The optional argument is the number of threads.

#![forbid(unsafe_code)]

use std::error::Error;
use std::hint::black_box;
use std::io::{self, Write as _};
use std::time::Instant;

use thin_rust_par::{Pool, join, map, sort_unstable_by};

const ROUNDS: usize = 101;

/// Dependent steps that the compiler cannot run side by side.
fn spin(seed: u64, steps: u64) -> u64 {
    (0..steps).fold(seed, |value, step| {
        black_box(value)
            .wrapping_mul(0xd6e8_feb8_6659_fd93)
            .rotate_left(23)
            ^ step
    })
}

/// One measured call. Its result is the same in every form.
type Work<'a> = &'a (dyn Fn() -> u64 + Sync);

/// Print the median, the tenth and the ninetieth percentile of each form in microseconds.
#[expect(
    clippy::disallowed_methods,
    reason = "the table is this benchmark's result on standard output"
)]
fn compare(name: &str, work: Work<'_>, pools: &[Pool; 2]) -> Result<(), Box<dyn Error>> {
    let expected = work();
    let mut times = [const { Vec::new() }; 3];
    for round in 0..ROUNDS {
        // Each form goes first in a third of the rounds.
        for turn in 0..3 {
            let form = (round + turn) % 3;
            let start = Instant::now();
            let result = match form {
                0 => work(),
                _ => pools[form - 1].install(work)?,
            };
            times[form].push(start.elapsed().as_nanos());
            assert_eq!(result, expected, "{name}: the forms agree");
        }
    }
    let mut out = io::stdout().lock();
    write!(out, "{name}")?;
    for column in &mut times {
        column.sort_unstable();
        let [median, low, high] =
            [ROUNDS / 2, ROUNDS / 10, ROUNDS * 9 / 10].map(|index| column[index]);
        write!(
            out,
            " | {}.{} ({}-{})",
            median / 1000,
            median % 1000 / 100,
            low / 1000,
            high / 1000
        )?;
    }
    writeln!(out)?;
    Ok(())
}

#[expect(
    clippy::disallowed_methods,
    reason = "the table is this benchmark's result on standard output"
)]
fn main() -> Result<(), Box<dyn Error>> {
    // Cargo adds `--bench`, which is not a number.
    let threads = std::env::args()
        .find_map(|argument| argument.parse().ok())
        .unwrap_or(8);
    let pools = [
        Pool::builder(threads).scoped().build()?,
        Pool::new(threads)?,
    ];
    writeln!(
        io::stdout().lock(),
        "threads {threads}, median (p10-p90) in microseconds\nwork | in order | scoped | standing"
    )?;
    let items: Vec<u64> = (0..256).collect();
    for steps in [10, 50, 200, 800, 3_200, 12_800] {
        let work = || {
            map(&items, |&x| spin(x, steps))
                .into_iter()
                .fold(0, u64::wrapping_add)
        };
        compare(&format!("map, 256 items of {steps} steps"), &work, &pools)?;
    }
    for steps in [1_000, 10_000, 100_000] {
        let work = || {
            let (a, b) = join(|| spin(1, steps), || spin(2, steps));
            a.wrapping_add(b)
        };
        compare(&format!("join, two of {steps} steps"), &work, &pools)?;
    }
    for length in [4_096_u64, 65_536] {
        let words: Vec<String> = (0..length)
            .map(|x| format!("http://example.org/{:016x}", spin(x, 4)))
            .collect();
        let sorted = || {
            let mut sorted: Vec<&str> = words.iter().map(String::as_str).collect();
            sort_unstable_by(&mut sorted, Ord::cmp);
            sorted
        };
        // The whole order is checked here, outside the timed calls.
        let mut reference: Vec<&str> = words.iter().map(String::as_str).collect();
        reference.sort_unstable();
        assert_eq!(sorted(), reference, "the sort in order");
        for pool in &pools {
            assert_eq!(pool.install(sorted)?, reference, "the sort on {pool:?}");
        }
        let work = || black_box(sorted()).len() as u64;
        compare(&format!("sort, {length} texts"), &work, &pools)?;
    }
    Ok(())
}
