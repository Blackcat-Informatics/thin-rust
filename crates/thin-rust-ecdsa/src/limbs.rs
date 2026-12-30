// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Unsigned integers of 256 bits, least significant limb first.
//!
//! A limb has 64 bits where pointers have 64 and 32 bits elsewhere. No function
//! here branches on a value or takes an address from one. Each runs at compile
//! time as well, for the constants and the tables.

use core::hint::black_box;

#[cfg(target_pointer_width = "64")]
pub(crate) type Limb = u64;
#[cfg(target_pointer_width = "64")]
type Wide = u128;
#[cfg(not(target_pointer_width = "64"))]
pub(crate) type Limb = u32;
#[cfg(not(target_pointer_width = "64"))]
type Wide = u64;

pub(crate) const BITS: usize = Limb::BITS as usize;
/// The number of limbs of 256 bits.
pub(crate) const N: usize = 256 / BITS;
pub(crate) type Limbs = [Limb; N];

pub(crate) const ZERO: Limbs = [0; N];
pub(crate) const ONE: Limbs = {
    let mut one = ZERO;
    one[0] = 1;
    one
};

/// `a + b + carry`, with the carry out.
#[inline]
pub(crate) const fn adc(a: Limb, b: Limb, carry: Limb) -> (Limb, Limb) {
    let sum = a as Wide + b as Wide + carry as Wide;
    (sum as Limb, (sum >> BITS) as Limb)
}

/// `a - b - borrow`, with the borrow out.
#[inline]
pub(crate) const fn sbb(a: Limb, b: Limb, borrow: Limb) -> (Limb, Limb) {
    let (first, one) = a.overflowing_sub(b);
    let (second, two) = first.overflowing_sub(borrow);
    (second, (one | two) as Limb)
}

/// `sum + a·b + carry`, which always fits two limbs.
#[inline]
pub(crate) const fn mac(sum: Limb, a: Limb, b: Limb, carry: Limb) -> (Limb, Limb) {
    let total = sum as Wide + a as Wide * b as Wide + carry as Wide;
    (total as Limb, (total >> BITS) as Limb)
}

/// Every bit for a `bit` of one and no bit for zero. [`black_box`] hides from
/// the compiler that only two values occur.
#[inline]
pub(crate) const fn mask(bit: Limb) -> Limb {
    black_box((0 as Limb).wrapping_sub(bit))
}

/// One for zero and zero for every other value.
#[inline]
pub(crate) const fn zero_bit(value: Limb) -> Limb {
    ((value | value.wrapping_neg()) >> (BITS - 1)) ^ 1
}

/// `b` where `mask` has every bit, and `a` where it has none.
#[inline]
pub(crate) const fn select(a: &Limbs, b: &Limbs, mask: Limb) -> Limbs {
    let mut out = ZERO;
    let mut i = 0;
    while i < N {
        out[i] = a[i] ^ (mask & (a[i] ^ b[i]));
        i += 1;
    }
    out
}

#[inline]
pub(crate) const fn add(a: &Limbs, b: &Limbs) -> (Limbs, Limb) {
    let mut out = ZERO;
    let mut carry = 0;
    let mut i = 0;
    while i < N {
        (out[i], carry) = adc(a[i], b[i], carry);
        i += 1;
    }
    (out, carry)
}

#[inline]
pub(crate) const fn sub(a: &Limbs, b: &Limbs) -> (Limbs, Limb) {
    let mut out = ZERO;
    let mut borrow = 0;
    let mut i = 0;
    while i < N {
        (out[i], borrow) = sbb(a[i], b[i], borrow);
        i += 1;
    }
    (out, borrow)
}

/// One if `a < b` and zero otherwise.
#[inline]
pub(crate) const fn below(a: &Limbs, b: &Limbs) -> Limb {
    sub(a, b).1
}

/// One if `a` is zero and zero otherwise.
#[inline]
pub(crate) const fn is_zero(a: &Limbs) -> Limb {
    let mut all = 0;
    let mut i = 0;
    while i < N {
        all |= a[i];
        i += 1;
    }
    zero_bit(all)
}

/// One if `0 < value < bound` and zero otherwise.
#[inline]
pub(crate) const fn in_range(value: &Limbs, bound: &Limbs) -> Limb {
    below(value, bound) & (is_zero(value) ^ 1)
}

/// Half of `a`, rounded down.
pub(crate) const fn half(a: &Limbs) -> Limbs {
    let mut out = ZERO;
    let mut i = 0;
    while i < N {
        out[i] = a[i] >> 1;
        if i + 1 < N {
            out[i] |= a[i + 1] << (BITS - 1);
        }
        i += 1;
    }
    out
}

/// The bit of weight `2^at`.
#[inline]
pub(crate) const fn bit(a: &Limbs, at: usize) -> u8 {
    (a[at / BITS] >> (at % BITS) & 1) as u8
}

/// The product, in twice as many limbs.
#[inline]
pub(crate) const fn mul_wide(a: &Limbs, b: &Limbs) -> [Limb; 2 * N] {
    let mut out = [0; 2 * N];
    let mut i = 0;
    while i < N {
        let mut carry = 0;
        let mut j = 0;
        while j < N {
            (out[i + j], carry) = mac(out[i + j], a[i], b[j], carry);
            j += 1;
        }
        out[i + N] = carry;
        i += 1;
    }
    out
}

/// The square, from each product of two different limbs once, doubled, and the
/// square of each limb.
#[inline]
pub(crate) const fn square_wide(a: &Limbs) -> [Limb; 2 * N] {
    let mut out = [0; 2 * N];
    let mut i = 0;
    while i < N {
        let mut carry = 0;
        let mut j = i + 1;
        while j < N {
            (out[i + j], carry) = mac(out[i + j], a[i], a[j], carry);
            j += 1;
        }
        out[i + N] = carry;
        i += 1;
    }
    let mut shifted = 0;
    let mut carry = 0;
    let mut i = 0;
    while i < N {
        let (low, high) = mac(0, a[i], a[i], 0);
        let even = out[2 * i] << 1 | shifted;
        let odd = out[2 * i + 1] << 1 | out[2 * i] >> (BITS - 1);
        shifted = out[2 * i + 1] >> (BITS - 1);
        (out[2 * i], carry) = adc(even, low, carry);
        (out[2 * i + 1], carry) = adc(odd, high, carry);
        i += 1;
    }
    out
}

/// Reads 32 bytes, most significant first.
#[inline]
pub(crate) const fn from_bytes(bytes: &[u8; 32]) -> Limbs {
    let mut out = ZERO;
    let mut i = 0;
    while i < 32 {
        out[i / (BITS / 8)] |= (bytes[31 - i] as Limb) << (i % (BITS / 8) * 8);
        i += 1;
    }
    out
}

/// Writes 32 bytes, most significant first.
#[inline]
#[expect(
    clippy::cast_possible_truncation,
    reason = "each byte is a cut of a limb"
)]
pub(crate) const fn to_bytes(a: &Limbs) -> [u8; 32] {
    let mut out = [0; 32];
    let mut i = 0;
    while i < 32 {
        out[31 - i] = (a[i / (BITS / 8)] >> (i % (BITS / 8) * 8)) as u8;
        i += 1;
    }
    out
}

/// Reads 64 hexadecimal digits, most significant first, as the standards print
/// their numbers. Spaces are passed over.
#[expect(
    clippy::panic,
    reason = "evaluated for constants alone, where a panic stops the build"
)]
pub(crate) const fn from_hex(text: &str) -> Limbs {
    let text = text.as_bytes();
    let mut out = ZERO;
    let mut digits = 0;
    let mut i = text.len();
    while i > 0 {
        i -= 1;
        let value = match text[i] {
            b'0'..=b'9' => text[i] - b'0',
            b'A'..=b'F' => text[i] - b'A' + 10,
            b' ' => continue,
            _ => panic!("a constant holds a byte that is no digit"),
        };
        out[digits / (BITS / 4)] |= (value as Limb) << (digits % (BITS / 4) * 4);
        digits += 1;
    }
    assert!(digits == 64, "a constant has 64 digits");
    out
}
