// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Find whether two arrays with regular strides can start a given distance
//! apart: they can only when the common divisor of the strides divides it.

#![forbid(unsafe_code)]

use thin_rust_gcd::gcd;

fn main() {
    let (first_stride, second_stride) = (96, 160);
    let step = gcd(first_stride, second_stride);
    assert_eq!(step, 32);
    assert!(64_u128.is_multiple_of(step));
    assert!(!48_u128.is_multiple_of(step));
    assert_eq!(gcd(u128::MAX, u128::MAX - 1), 1);
    assert_eq!(gcd(0, 0), 0);
}
