// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The greatest common divisor of two `u128` values.
//!
//! ```
//! use thin_rust_gcd::gcd;
//!
//! assert_eq!(gcd(96, 36), 12);
//! assert_eq!(gcd(0, 36), 36);
//! assert_eq!(gcd(0, 0), 0);
//! ```
//!
//! The crate links `core` only and allocates nothing. The running time depends
//! on the values, so do not use it on secrets.

#![forbid(unsafe_code)]
#![no_std]

/// The greatest common divisor of `a` and `b`. `gcd(0, n)` and `gcd(n, 0)`
/// are `n`, so `gcd(0, 0)` is 0.
///
/// Every pair of values has an answer. Euclid's algorithm takes fewer than 190
/// remainder steps for any pair.
#[must_use]
#[expect(
    clippy::cast_possible_truncation,
    reason = "both casts follow a test that the value fits in 64 bits"
)]
pub const fn gcd(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        // A 64-bit remainder is much cheaper than a 128-bit one.
        if a <= u64::MAX as u128 && b <= u64::MAX as u128 {
            let (mut x, mut y) = (a as u64, b as u64);
            while y != 0 {
                (x, y) = (y, x % y);
            }
            return x as u128;
        }
        (a, b) = (b, a % b);
    }
    a
}

/// Compiles the examples of the README as documentation tests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeExamples;
