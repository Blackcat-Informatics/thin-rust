// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The constants of carry-less-multiply folding, derived from the polynomial.
//!
//! The folding kernels work on the bit-reflected message: a 16-byte
//! little-endian load is a 128-bit integer whose bit `i` is the coefficient of
//! `x^(127 - i)` within that chunk. A 64-bit operand is read the same way (bit
//! `j` is `x^(63 - j)`), so [`frame64`] reverses the bits of a polynomial of
//! degree at most 63 written with bit `d` = `x^d`.
//!
//! A carry-less product of two such operands has bit `k` equal to the
//! coefficient of `x^(126 - k)` of the product. Read as a 128-bit chunk (bit
//! `k` = `x^(127 - k)`) that is `x` times the product. Each constant below
//! absorbs that factor of `x`, which is why they are `x^(n - 1)` rather than
//! `x^n`.
//!
//! Folding a 128-bit accumulator `F = H·x^64 + L` (`H` the low quadword of the
//! load, `L` the high one) forward over `D` bits of later data replaces
//! `F·x^D` by `H·(x^(D + 63) mod P) + L·(x^(D - 1) mod P)`, which is congruent
//! modulo `P` and of degree below 128. It is then added to the data it was
//! folded over.

use crate::POLYNOMIAL;

/// `x^n mod P`, bit `d` = `x^d`.
const fn x_pow_mod(n: u32) -> u64 {
    let mut remainder: u64 = 1;
    let mut i = 0;
    while i < n {
        remainder <<= 1;
        if remainder & (1 << 32) != 0 {
            remainder ^= POLYNOMIAL;
        }
        i += 1;
    }
    remainder
}

const fn frame64(polynomial: u64) -> u64 {
    polynomial.reverse_bits()
}

/// The operands that fold an accumulator forward over `distance` bits: the one
/// for `H`, then the one for `L`.
const fn forward(distance: u32) -> [u64; 2] {
    [
        frame64(x_pow_mod(distance + 63)),
        frame64(x_pow_mod(distance - 1)),
    ]
}

/// Folds forward over 256 bytes.
#[cfg(target_arch = "x86_64")]
pub(crate) const BY_2048: [u64; 2] = forward(2048);
/// Folds forward over 64 bytes.
pub(crate) const BY_512: [u64; 2] = forward(512);
/// Folds forward over 16 bytes.
pub(crate) const BY_128: [u64; 2] = forward(128);

/// The constants that bring a 128-bit accumulator down to the register. 64-bit
/// Arm does that with its `crc32` instructions.
#[cfg(target_arch = "x86_64")]
pub(crate) mod reduction {
    use super::{POLYNOMIAL, frame64, x_pow_mod};

    /// Reduces the accumulator times `x^32` to 96 bits: `x^95 mod P`.
    pub(crate) const TO_96: u64 = frame64(x_pow_mod(95));
    /// Reduces 96 bits to 64: `x^63 mod P`.
    pub(crate) const TO_64: u64 = frame64(x_pow_mod(63));
    /// Barrett's `floor(x^64 / P)`.
    pub(crate) const QUOTIENT: u64 = frame64(barrett_quotient());
    /// `P` itself, with its `x^32` term.
    pub(crate) const DIVISOR: u64 = frame64(POLYNOMIAL);

    /// `floor(x^64 / P)` by long division, bit `d` = `x^d` (degree 32).
    pub(super) const fn barrett_quotient() -> u64 {
        let mut remainder: u128 = 1 << 64;
        let mut quotient: u64 = 0;
        let mut bit = 64;
        while bit >= 32 {
            if remainder & (1 << bit) != 0 {
                quotient |= 1 << (bit - 32);
                remainder ^= (POLYNOMIAL as u128) << (bit - 32);
            }
            bit -= 1;
        }
        quotient
    }
}

#[cfg(test)]
mod tests {
    use super::{POLYNOMIAL, x_pow_mod};

    /// Polynomial product over GF(2), bit `d` = `x^d`.
    fn multiply(a: u64, b: u64) -> u128 {
        (0..64)
            .filter(|bit| b >> bit & 1 == 1)
            .fold(0u128, |product, bit| product ^ (u128::from(a) << bit))
    }

    #[cfg(target_arch = "x86_64")]
    #[test]
    fn barrett_quotient_divides_x64() {
        // x^64 = q·P + r with deg r < 32.
        let quotient = super::reduction::barrett_quotient();
        let remainder = (1u128 << 64) ^ multiply(quotient, POLYNOMIAL);
        assert!(remainder < 1 << 32);
    }

    #[test]
    fn powers_reduce_consistently() {
        // x^(a+b) mod P = (x^a mod P)(x^b mod P) mod P.
        let reduce = |mut value: u128| {
            for bit in (32..128).rev() {
                if value >> bit & 1 == 1 {
                    value ^= u128::from(POLYNOMIAL) << (bit - 32);
                }
            }
            value
        };
        assert_eq!(
            reduce(multiply(x_pow_mod(300), x_pow_mod(275))),
            u128::from(x_pow_mod(575))
        );
        assert_eq!(x_pow_mod(31), 1 << 31);
        assert_eq!(x_pow_mod(32), POLYNOMIAL ^ (1 << 32));
    }
}
