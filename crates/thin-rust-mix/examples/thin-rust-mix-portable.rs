// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Make the same test data twice from one seed, start in the middle of a
//! stream and keep zero out of a vector.

#![forbid(unsafe_code)]

use thin_rust_mix::{
    LCG64_MMIX_INCREMENT, fill_signed_unit_nonzero, lcg64_next, signed_unit_nonzero, splitmix64_at,
    splitmix64_next,
};

/// A vector that depends on the seed alone.
fn vector(seed: u64) -> [f64; 8] {
    let mut state = seed;
    let mut out = [0.0; 8];
    fill_signed_unit_nonzero(&mut state, &mut out, 0.25);
    out
}

fn main() {
    // The first published output from the seed 1234567.
    let seed = 1_234_567;
    let mut state = seed;
    assert_eq!(splitmix64_next(&mut state), 6_457_827_717_110_365_317);

    // Output 100 from the seed, without the 99 before it.
    let mut last = 0;
    state = seed;
    for _ in 0..100 {
        last = splitmix64_next(&mut state);
    }
    assert_eq!(splitmix64_at(seed, 99), last);

    // Independent workers can fill disjoint ranges in any order.
    let mut partitioned = [0; 17];
    for range in [9..17, 0..9] {
        for index in range {
            partitioned[index] = splitmix64_at(seed, index as u64);
        }
    }
    let mut joined = [0; 17];
    state = seed;
    thin_rust_mix::fill_splitmix64(&mut state, &mut joined);
    assert_eq!(partitioned, joined);

    let made = vector(seed);
    assert_eq!(made.map(f64::to_bits), vector(seed).map(f64::to_bits));
    assert_ne!(made.map(f64::to_bits), vector(seed + 1).map(f64::to_bits));
    assert!(made.iter().all(|part| (-1.0..1.0).contains(part)));

    // The one draw that gives zero takes the substitute.
    assert_eq!(
        signed_unit_nonzero(1 << 63, 0.25).to_bits(),
        0.25_f64.to_bits()
    );

    let mut state = 0;
    assert_eq!(
        lcg64_next(&mut state, LCG64_MMIX_INCREMENT),
        LCG64_MMIX_INCREMENT
    );
}
