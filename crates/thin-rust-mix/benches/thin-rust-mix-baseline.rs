// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Time one draw of each stream, and one word of a block that is mixed.
//!
//! Prints one line for each operation: the median, the least and the greatest
//! time of one draw or word in nanoseconds over 25 batches. A batch is 2,000
//! blocks of 1,024 draws or words.

#![forbid(unsafe_code)]

use std::hint::black_box;
use std::io::{self, Write as _};
use std::time::Instant;

use thin_rust_mix::{
    lcg64_next, signed_unit_next, signed_unit_step, splitmix64_finalize, splitmix64_next,
    splitmix64_step,
};

const BLOCK: u32 = 1024;
const BLOCKS: u32 = 2000;

#[expect(
    clippy::disallowed_methods,
    reason = "the table is this benchmark's result on standard output"
)]
fn line(name: &str, mut block: impl FnMut()) -> io::Result<()> {
    let mut each = [0.0; 25];
    // The first batch warms up and is overwritten.
    for index in [0].into_iter().chain(0..each.len()) {
        let start = Instant::now();
        for _ in 0..BLOCKS {
            block();
        }
        each[index] = start.elapsed().as_secs_f64() * 1e9 / f64::from(BLOCK * BLOCKS);
    }
    each.sort_by(f64::total_cmp);
    let [least, .., greatest] = each;
    writeln!(
        io::stdout(),
        "{name:<20} {:>8.3} {least:>8.3} {greatest:>8.3}",
        each[12]
    )
}

/// Times the sum of a block of draws from one running state.
fn stream(name: &str, mut draw: impl FnMut(&mut u64) -> u64) -> io::Result<()> {
    let mut state = 1;
    line(name, || {
        let sum = (0..BLOCK).fold(0_u64, |sum, _| sum.wrapping_add(draw(&mut state)));
        black_box(sum);
    })
}

/// The same for numbers.
fn numbers(name: &str, mut draw: impl FnMut(&mut u64) -> f64) -> io::Result<()> {
    let mut state = 1;
    line(name, || {
        let sum = (0..BLOCK).fold(0.0, |sum, _| sum + draw(&mut state));
        black_box(sum);
    })
}

fn main() -> io::Result<()> {
    let mut words: Vec<u64> = (0..u64::from(BLOCK)).collect();
    line("splitmix64_finalize", || {
        for word in black_box(&mut words) {
            *word = splitmix64_finalize(*word);
        }
    })?;
    stream("splitmix64_next", splitmix64_next)?;
    stream("splitmix64_step", |state| {
        *state = splitmix64_step(*state);
        *state
    })?;
    stream("lcg64_next", |state| lcg64_next(state, 1))?;
    numbers("signed_unit_next", signed_unit_next)?;
    numbers("signed_unit_step", signed_unit_step)
}
