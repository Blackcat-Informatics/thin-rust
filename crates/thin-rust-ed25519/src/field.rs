// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The field of `p = 2^255 − 19` elements.
//!
//! A target with 64-bit pointers uses the element of [`wide`], every other one
//! that of [`narrow`]. Both have the same functions and give the same encoded
//! bytes. No function here branches on the value of an element, except those
//! whose names end in `_public`.
//!
//! Every function that the tables of multiples need runs at compile time, so
//! the constants of the curve are computed from their definitions.

#[cfg(any(test, not(target_pointer_width = "64")))]
mod narrow;
#[cfg(any(test, target_pointer_width = "64"))]
mod wide;

use core::hint::black_box;

#[cfg(not(target_pointer_width = "64"))]
pub(crate) use narrow::Element;
#[cfg(target_pointer_width = "64")]
pub(crate) use wide::Element;

/// A square root of −1. As 2 is not a square modulo `p`, its power
/// `(p − 1)/2` is −1, and the power `(p − 1)/4` is a root of that.
/// `(p − 1)/4 = 2·(2^252 − 3) + 1`.
pub(crate) const ROOT_OF_MINUS_ONE: Element = {
    let two = Element::small(2);
    two.pow_252_3().square().mul(two)
};

/// The constant of the curve `−x² + y² = 1 + d·x²·y²`, `d = −121665/121666`.
pub(crate) const D: Element = Element::ZERO
    .sub(Element::small(121_665))
    .mul(Element::small(121_666).invert());

/// Reads 32 bytes as four little-endian words.
#[inline]
pub(crate) const fn words(bytes: &[u8; 32]) -> [u64; 4] {
    let mut words = [0; 4];
    let mut i = 0;
    while i < 32 {
        words[i / 8] |= (bytes[i] as u64) << (i % 8 * 8);
        i += 1;
    }
    words
}

/// Writes four words as 32 little-endian bytes.
#[inline]
pub(crate) const fn bytes(words: [u64; 4]) -> [u8; 32] {
    let mut bytes = [0; 32];
    let mut i = 0;
    while i < 32 {
        bytes[i] = words[i / 8].to_le_bytes()[i % 8];
        i += 1;
    }
    bytes
}

/// Every bit set when `a` and `b` are equal and no bit otherwise, without a
/// branch. `black_box` hides from the compiler that only two values occur.
#[inline]
pub(crate) fn equal_mask(a: u8, b: u8) -> u64 {
    let difference = u64::from(a ^ b);
    // Only zero borrows into the top bit.
    black_box(0_u64.wrapping_sub(difference.wrapping_sub(1) >> 63))
}

impl Element {
    /// The square of the square, `times` in all.
    #[inline(never)]
    const fn square_times(mut self, times: u32) -> Self {
        let mut done = 0;
        while done < times {
            self = self.square();
            done += 1;
        }
        self
    }

    /// The powers `11` and `2^250 − 1`.
    ///
    /// Write `e(n)` for the power `2^n − 1`. Then `e(m + n)` is `e(m)`, squared
    /// `n` times, times `e(n)`, so that 1, 5, 10, 20, 40, 50, 100, 200 and 250
    /// ones follow from sums. `e(5)`, which is 31 = 22 + 9, comes from the
    /// powers 2, 9, 11 and 22, since the inverse needs the power 11 as well.
    const fn chain(self) -> (Self, Self) {
        let two = self.square();
        let nine = two.square_times(2).mul(self);
        let eleven = nine.mul(two);
        let e5 = eleven.square().mul(nine);
        let e10 = e5.square_times(5).mul(e5);
        let e20 = e10.square_times(10).mul(e10);
        let e40 = e20.square_times(20).mul(e20);
        let e50 = e40.square_times(10).mul(e10);
        let e100 = e50.square_times(50).mul(e50);
        let e200 = e100.square_times(100).mul(e100);
        (eleven, e200.square_times(50).mul(e50))
    }

    /// The inverse, and zero for zero: the power
    /// `p − 2 = 2^5·(2^250 − 1) + 11`.
    pub(crate) const fn invert(self) -> Self {
        let (eleven, e250) = self.chain();
        e250.square_times(5).mul(eleven)
    }

    /// The power `(p − 5)/8 = 2^252 − 3 = 2^2·(2^250 − 1) + 1`.
    pub(crate) const fn pow_252_3(self) -> Self {
        self.chain().1.square_times(2).mul(self)
    }

    /// Whether the value is a multiple of `p`.
    pub(crate) const fn is_zero_public(self) -> bool {
        let w = self.to_words();
        w[0] | w[1] | w[2] | w[3] == 0
    }

    /// The low bit of the representative below `p`.
    pub(crate) const fn parity(self) -> u64 {
        self.to_words()[0] & 1
    }

    /// A square root of `u/v`, if there is one. `v` is not zero, and the slacks
    /// of both are at most 3.
    ///
    /// The candidate is `u·v³·(u·v⁷)^((p − 5)/8)`, by RFC 8032, section 5.1.3.
    pub(crate) const fn root_of_quotient_public(u: Self, v: Self) -> Option<Self> {
        let v3 = v.square().mul(v);
        let uv7 = v3.square().mul(v).mul(u);
        let root = uv7.pow_252_3().mul(v3).mul(u);
        let check = root.square().mul(v);
        // The product with 1 has slack 1, which a difference needs.
        if check.sub(u.scale(1)).is_zero_public() {
            Some(root)
        } else if check.add(u).is_zero_public() {
            Some(root.mul(ROOT_OF_MINUS_ONE))
        } else {
            None
        }
    }

    /// The limbs of `self` where `mask` has every bit, and none where it has
    /// none.
    #[inline]
    pub(crate) fn masked(self, mask: u64) -> Self {
        self.zip(self, |limb, _| limb & mask)
    }

    /// The union of the limbs. One of the two is all zeros.
    #[inline]
    pub(crate) fn union(self, other: Self) -> Self {
        self.zip(other, |a, b| a | b)
    }

    /// `other` where `mask` has every bit, and `self` where it has none.
    #[inline]
    pub(crate) fn select(self, other: Self, mask: u64) -> Self {
        self.zip(other, |a, b| a ^ (mask & (a ^ b)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oracle::{self, Number, add_mod, mul_mod, numbers, p, pow_mod, reduce, sub_mod};

    #[test]
    fn the_constants_follow_from_their_definitions() {
        let minus = |value| sub_mod(oracle::ZERO, oracle::small(value), p());
        let d = D.to_words();
        assert_eq!(mul_mod(d, oracle::small(121_666), p()), minus(121_665));
        // The value that RFC 8032 prints in its table 1.
        assert_eq!(
            d,
            oracle::decimal(
                "37095705934669439343138083508754565189542113879843219016388785533085940283555"
            )
        );
        let root = ROOT_OF_MINUS_ONE.to_words();
        assert_eq!(mul_mod(root, root, p()), minus(1));
    }

    /// Checks each function of one form of the element against plain
    /// arithmetic, on operands up to the largest that a caller gives.
    macro_rules! agrees {
        ($name:ident, $form:ident) => {
            #[test]
            fn $name() {
                use super::$form::Element;

                let value = |number: Number| {
                    let mut low = number;
                    low[3] &= u64::MAX >> 1;
                    (Element::from_words(number), reduce(&low, p()))
                };
                let check = |element: Element, expected: Number| {
                    assert_eq!(element.to_words(), expected);
                };
                check(Element::ZERO, oracle::ZERO);
                check(Element::ONE, oracle::ONE);
                let numbers = numbers(6, 1);
                for &a in &numbers {
                    let (x, a) = value(a);
                    check(x, a);
                    check(x.square(), mul_mod(a, a, p()));
                    let factor = 121_665;
                    check(
                        x.scale(factor),
                        mul_mod(a, oracle::small(factor.into()), p()),
                    );
                    for &b in &numbers {
                        let (y, b) = value(b);
                        let (sum, less) = (add_mod(a, b, p()), sub_mod(a, b, p()));
                        check(x.mul(y), mul_mod(a, b, p()));
                        check(x.add(y), sum);
                        check(x.sub(y), less);
                        check(x.zip(y, |_, limb| limb), b);
                        // The factors of a doubling have the largest slacks,
                        // here 4 and 5.
                        let (e, f) = (x.add(y).sub(x), y.add(y).add(x.sub(y)));
                        check(e, b);
                        check(f, sum);
                        check(e.mul(f), mul_mod(b, sum, p()));
                        check(f.mul(e), mul_mod(b, sum, p()));
                        check(x.sub(y).square(), mul_mod(less, less, p()));
                        check(x.add(y).square(), mul_mod(sum, sum, p()));
                    }
                }
            }
        };
    }

    agrees!(four_words_agree_with_plain_arithmetic, wide);
    agrees!(ten_limbs_agree_with_plain_arithmetic, narrow);

    #[test]
    fn powers_roots_and_inverses_agree_with_plain_arithmetic() {
        // (p − 5)/8 = 2^252 − 3 and p − 2.
        let eighth = sub_mod(
            oracle::power_of_two_plus(252, oracle::ZERO),
            oracle::small(3),
            p(),
        );
        let inverse = sub_mod(oracle::ZERO, oracle::small(2), p());
        for number in numbers(3, 2) {
            let x = Element::from_words(number);
            let a = x.to_words();
            assert_eq!(x.pow_252_3().to_words(), pow_mod(a, eighth, p()));
            assert_eq!(x.invert().to_words(), pow_mod(a, inverse, p()));

            // u/v = a² has a root and 2·a² none, for 2 is not a square.
            let v = Element::small(5);
            let u = x.square().mul(v);
            let root = Element::root_of_quotient_public(u, v).expect("a² is a square");
            assert_eq!(root.square().to_words(), x.square().to_words());
            let twice = Element::root_of_quotient_public(u.scale(2), v);
            assert_eq!(twice.is_none(), !x.is_zero_public());
        }
    }

    #[test]
    fn masks_and_choices_take_one_of_two() {
        for a in 0..=u8::MAX {
            for b in 0..=u8::MAX {
                assert_eq!(equal_mask(a, b), if a == b { u64::MAX } else { 0 });
            }
        }
        let numbers = numbers(4, 3);
        for pair in numbers.windows(2) {
            let (x, y) = (Element::from_words(pair[0]), Element::from_words(pair[1]));
            assert_eq!(x.select(y, 0).to_words(), x.to_words());
            assert_eq!(x.select(y, u64::MAX).to_words(), y.to_words());
            let union = x.masked(0).union(y.masked(u64::MAX));
            assert_eq!(union.to_words(), y.to_words());
        }
    }

    #[test]
    fn words_and_bytes_are_little_endian() {
        let input = core::array::from_fn(|i| u8::try_from(i).unwrap() + 1);
        assert_eq!(words(&input)[1], 0x100f_0e0d_0c0b_0a09);
        assert_eq!(bytes(words(&input)), input);
    }
}
