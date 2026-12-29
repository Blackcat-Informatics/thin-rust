// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The boundary cases, and agreement with a binary algorithm on limbs.

#![forbid(unsafe_code)]

use thin_rust_gcd::gcd;
use thin_rust_testkit::exact::Natural;

/// Evaluated at compile time, so the function is usable in a `const` item.
const COMPILE_TIME: u128 = gcd(96, 160);

#[test]
fn zero_and_the_width_boundaries() {
    assert_eq!(COMPILE_TIME, 32);
    assert_eq!(gcd(0, 0), 0);
    for n in [1, 7, u128::from(u64::MAX), 1 << 64, u128::MAX] {
        assert_eq!(gcd(0, n), n);
        assert_eq!(gcd(n, 0), n);
        assert_eq!(gcd(n, n), n);
        assert_eq!(gcd(1, n), 1);
    }
    assert_eq!(gcd(u128::MAX, u128::MAX - 1), 1);
    // The answer itself needs more than 64 bits.
    assert_eq!(gcd(3 << 100, 1 << 101), 1 << 100);
}

/// Consecutive Fibonacci numbers take Euclid's algorithm the most steps.
#[test]
fn the_longest_runs_end_at_one() {
    let (mut a, mut b) = (1_u128, 1_u128);
    while let Some(next) = a.checked_add(b) {
        (a, b) = (b, next);
        assert_eq!(gcd(a, b), 1);
        assert_eq!(gcd(b, a), 1);
    }
}

/// Pairs on both sides of 64 bits, with a shared factor in most of them.
#[test]
fn agrees_with_the_exact_oracle() {
    let mut state = 0x9e37_79b9_7f4a_7c15_u64;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    for round in 0..4000_u32 {
        let factor = u128::from(next() >> (round % 47)).max(1);
        let mut value = || {
            let wide = (u128::from(next()) << 64) | u128::from(next());
            (wide >> (round % 128)) / factor * factor
        };
        let (a, b) = (value(), value());
        let exact = Natural::from_u128(a).gcd(&Natural::from_u128(b));
        assert_eq!(Some(gcd(a, b)), exact.to_u128(), "{a} {b}");
    }
}
