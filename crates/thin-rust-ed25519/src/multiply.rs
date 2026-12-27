// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Multiples of the base point for a secret scalar, and the combination that
//! verification needs for public ones.

use thin_rust_block::SecretArray;

use crate::field::{Element, equal_mask};
use crate::point::{Addend, AffineAddend, Extended, Factors, Projective};
use crate::tables::{NOTHING, ODD, ODD_WIDTH, WINDOWS};

/// `scalar·B` for a scalar below `2^255`.
///
/// With `scalar = Σ dᵢ·16^i` and digits from −8 to 8 this is
/// `Σ d₂ⱼ·256^j·B + 16·Σ d₂ⱼ₊₁·256^j·B`: 64 additions from a table of 32 rows and
/// four doublings. The steps and the memory that they read do not depend on
/// the scalar.
pub(crate) fn base(scalar: &[u64; 4]) -> Extended {
    let digits = signed_digits(scalar);
    let mut sum = Extended::NEUTRAL;
    for (row, pair) in WINDOWS.iter().zip(digits.as_chunks::<2>().0) {
        sum = sum.add_affine(pick(row, pair[1])).extended();
    }
    let mut upper = sum.projective();
    for _ in 0..3 {
        upper = upper.double().projective();
    }
    sum = upper.double().extended();
    for (row, pair) in WINDOWS.iter().zip(digits.as_chunks::<2>().0) {
        sum = sum.add_affine(pick(row, pair[0])).extended();
    }
    sum
}

/// The digits of a scalar below `2^255` to the base 16, from −8 to 7, and the
/// last one up to 8.
fn signed_digits(scalar: &[u64; 4]) -> SecretArray<i8, 64> {
    let mut digits = SecretArray::default();
    let mut carry = 0;
    for (i, digit) in digits.iter_mut().enumerate() {
        let value = (scalar[i / 16] >> (i % 16 * 4) & 15) as i8 + carry;
        // The last digit stays: it is at most 7 and a carry.
        carry = if i < 63 { (value + 8) >> 4 } else { 0 };
        *digit = value - (carry << 4);
    }
    digits
}

/// `digit·P` for a row of the multiples 1 to 8 of `P`. Reads the whole row.
#[inline]
fn pick(row: &[AffineAddend; 8], digit: i8) -> AffineAddend {
    let magnitude = digit.unsigned_abs();
    let none = equal_mask(magnitude, 0);
    let mut sum = NOTHING.sum.masked(none);
    let mut difference = NOTHING.difference.masked(none);
    let mut twist = Element::ZERO;
    for (entry, number) in row.iter().zip(1..) {
        let mask = equal_mask(magnitude, number);
        sum = sum.union(entry.sum.masked(mask));
        difference = difference.union(entry.difference.masked(mask));
        twist = twist.union(entry.twist.masked(mask));
    }
    // The inverse of a point has the other sign of `x`.
    let negative = equal_mask(digit.cast_unsigned() >> 7, 1);
    AffineAddend {
        sum: sum.select(difference, negative),
        difference: difference.select(sum, negative),
        twist: twist.select(Element::ZERO.sub(twist), negative),
    }
}

/// `s·B − k·A`, for public `s` and `k`. The time depends on both.
///
/// Both scalars are written with few digits that are not zero. From the highest
/// place down, one doubling serves both sums, and a digit adds or subtracts an
/// odd multiple from a table.
pub(crate) fn difference_public(s: &[u64; 4], k: &[u64; 4], key: &OddMultiples) -> Projective {
    let of_base = Sparse::new(s, ODD_WIDTH);
    let of_key = Sparse::new(k, POINT_WIDTH);

    let mut sum = Projective::NEUTRAL;
    for place in (0..of_base.len.max(of_key.len)).rev() {
        let mut factors = sum.double();
        if let Some((entry, plus)) = of_base.at(place) {
            factors = step_affine(factors.extended(), ODD[entry], plus);
        }
        if let Some((entry, plus)) = of_key.at(place) {
            factors = step(factors.extended(), key[entry], !plus);
        }
        sum = factors.projective();
    }
    sum
}

/// The width of the digits for the key.
const POINT_WIDTH: usize = 5;

/// The public addends used by every verification under the same key.
pub(crate) type OddMultiples = [Addend; 1 << (POINT_WIDTH - 2)];

#[inline]
fn step(sum: Extended, addend: Addend, plus: bool) -> Factors {
    if plus {
        sum.add(addend)
    } else {
        sum.subtract(addend)
    }
}

#[inline]
fn step_affine(sum: Extended, addend: AffineAddend, plus: bool) -> Factors {
    if plus {
        sum.add_affine(addend)
    } else {
        sum.subtract_affine(addend)
    }
}

/// The multiples 1, 3, 5 and so on of a point.
pub(crate) fn odd_multiples(point: Extended) -> OddMultiples {
    let twice = point.projective().double().extended().addend();
    let mut multiple = point;
    let mut addends = [point.addend(); 1 << (POINT_WIDTH - 2)];
    for addend in addends.iter_mut().skip(1) {
        multiple = multiple.add(twice).extended();
        *addend = multiple.addend();
    }
    addends
}

/// A public scalar as a sum of `digit·2^i` with few digits that are not zero.
///
/// Each digit of the width `w` is odd and lies between `−2^(w−1)` and
/// `2^(w−1)`, and at least `w − 1` zeros follow it.
struct Sparse {
    digits: [i8; 257],
    /// One more than the place of the last digit that is not zero.
    len: usize,
}

impl Sparse {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a window has at most 8 bits, and a digit of it at most 7 and a sign"
    )]
    fn new(scalar: &[u64; 4], width: usize) -> Self {
        let mut sparse = Self {
            digits: [0; 257],
            len: 0,
        };
        let mut carry = 0;
        let mut place = 0;
        while place < 257 {
            let word = place / 64;
            let Some(&low) = scalar.get(word) else {
                // Only a carry is left.
                if carry == 1 {
                    sparse.digits[place] = 1;
                    sparse.len = place + 1;
                }
                break;
            };
            let high = scalar.get(word + 1).copied().unwrap_or(0);
            let bits = low >> (place % 64) | high << 1 << (63 - place % 64);
            // Skip the places whose bit equals the carry: their digit is zero,
            // and the carry goes on.
            let same = if carry == 1 { !bits } else { bits }.trailing_zeros() as usize;
            if same > 0 {
                place += same;
                continue;
            }
            let window = (bits & ((1 << width) - 1)) as i16 + carry;
            carry = window >> (width - 1);
            sparse.digits[place] = (window - (carry << width)) as i8;
            sparse.len = place + 1;
            place += width;
        }
        sparse
    }

    /// The digit at `place`, if it is not zero: the index of its magnitude among
    /// the odd numbers, and whether it is above zero.
    #[inline]
    fn at(&self, place: usize) -> Option<(usize, bool)> {
        let digit = self.digits[place];
        (digit != 0).then(|| (usize::from(digit.unsigned_abs() / 2), digit > 0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oracle::{self, add_mod, numbers, order};
    use crate::point::BASE;
    use std::vec::Vec;

    /// `scalar·point`, one bit at a time.
    fn slowly(scalar: &[u64; 4], point: Extended) -> Extended {
        let mut sum = Extended::NEUTRAL;
        for bit in (0..256).rev() {
            sum = sum.projective().double().extended();
            if scalar[bit / 64] >> (bit % 64) & 1 == 1 {
                sum = sum.add(point.addend()).extended();
            }
        }
        sum
    }

    fn encoded(point: Extended) -> [u8; 32] {
        point.normalized().encode_normalized()
    }

    #[test]
    fn a_multiple_from_the_table_equals_one_bit_by_bit() {
        // In turn: each digit 0, each digit 7, the digit −8 in every place
        // below the last with 8 there, and a carry from the first place to the
        // last.
        const SEVENS: u64 = 0x7777_7777_7777_7777;
        let fixed = [
            [0; 4],
            [SEVENS; 4],
            [SEVENS + 1, SEVENS, SEVENS, SEVENS],
            [u64::MAX, u64::MAX, u64::MAX, u64::MAX >> 1],
        ];
        assert_eq!(signed_digits(&fixed[1])[..], [7; 64]);
        let extreme = signed_digits(&fixed[2]);
        assert_eq!((&extreme[..63], extreme[63]), (&[-8; 63][..], 8));
        for mut scalar in numbers(40, 9).into_iter().chain(fixed) {
            scalar[3] &= u64::MAX >> 1;
            let expected = encoded(slowly(&scalar, BASE));
            assert_eq!(encoded(base(&scalar)), expected, "{scalar:x?}");
        }
    }

    #[test]
    fn sparse_digits_add_up_to_the_scalar() {
        for scalar in numbers(40, 10) {
            for width in [POINT_WIDTH, ODD_WIDTH] {
                let sparse = Sparse::new(&scalar, width);
                // Modulo 2^256 − 1, where 2^256 is 1.
                let modulus = [u64::MAX; 4];
                let mut sum = oracle::ZERO;
                for place in (0..257).rev() {
                    sum = add_mod(sum, sum, modulus);
                    if let Some((digit, plus)) = sparse.at(place) {
                        assert!(place < sparse.len && digit < 1 << (width - 2));
                        let digit = oracle::small(u64::try_from(2 * digit + 1).unwrap());
                        sum = if plus {
                            add_mod(sum, digit, modulus)
                        } else {
                            oracle::sub_mod(sum, digit, modulus)
                        };
                    }
                }
                assert_eq!(sum, oracle::reduce(&scalar, modulus));
            }
        }
    }

    #[test]
    fn a_difference_equals_two_multiples_made_bit_by_bit() {
        // A key with a part of small order: y = 0 has order 4.
        let quarter = Extended::decode_public(&[0; 32]).expect("(√−1, 0) is a point");
        let numbers: Vec<_> = numbers(20, 11)
            .iter()
            .map(|number| oracle::reduce(number, order()))
            .collect();
        for (i, k) in numbers.iter().enumerate() {
            let s = &numbers[(i * 7 + 3) % numbers.len()];
            let mut key = slowly(&oracle::small(i as u64 + 2), BASE);
            if i % 2 == 0 {
                key = key.add(quarter.addend()).extended();
            }
            let expected = slowly(s, BASE).subtract(slowly(k, key).addend());
            let found = difference_public(s, k, &odd_multiples(key));
            assert_eq!(found.encode(), encoded(expected.extended()));
        }
        // −B + B is the neutral point.
        assert_eq!(
            difference_public(&oracle::ONE, &oracle::ONE, &odd_multiples(BASE)).encode(),
            encoded(Extended::NEUTRAL)
        );
    }
}
