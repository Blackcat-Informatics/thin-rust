// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Integers modulo the group order `L = 2^252 + 27742317777372353535851937790883648493`,
//! in four little-endian words.
//!
//! No function here branches on a value or indexes with it, except
//! [`is_reduced_public`].

use core::hint::black_box;

/// The order of the base point.
pub(crate) const L: [u64; 4] = [0x5812_631a_5cf5_d3ed, 0x14de_f9de_a2f7_9cd6, 0, 1 << 60];

/// `⌊2^512 / L⌋`, by long division one bit at a time.
const RECIPROCAL: [u64; 5] = {
    let mut quotient = [0; 5];
    let mut rest = [0; 4];
    let mut bit = 513;
    while bit > 0 {
        bit -= 1;
        // The rest is below L, so its double fits.
        rest = [
            rest[0] << 1 | (bit == 512) as u64,
            rest[1] << 1 | rest[0] >> 63,
            rest[2] << 1 | rest[1] >> 63,
            rest[3] << 1 | rest[2] >> 63,
        ];
        let (less, borrow) = subtract(rest, L);
        if !borrow {
            rest = less;
            quotient[bit / 64] |= 1 << (bit % 64);
        }
    }
    quotient
};

/// `a − b` modulo `2^256`, and whether `b` is the larger one.
const fn subtract(a: [u64; 4], b: [u64; 4]) -> ([u64; 4], bool) {
    let mut rest = [0; 4];
    let mut borrow = false;
    let mut i = 0;
    while i < 4 {
        // `borrowing_sub` does not run at compile time in stable Rust.
        let (less, first) = a[i].overflowing_sub(b[i]);
        let (less, second) = less.overflowing_sub(borrow as u64);
        rest[i] = less;
        borrow = first | second;
        i += 1;
    }
    (rest, borrow)
}

/// Adds `a·b` to the low words of `sum`. The caller leaves room for the result,
/// or wants it modulo the length of `sum`.
#[inline]
fn add_product<const N: usize>(sum: &mut [u64; N], a: &[u64], b: &[u64]) {
    for (i, &a) in a.iter().enumerate() {
        let mut carry = 0;
        let mut upper = sum.iter_mut().skip(i);
        for (&b, word) in b.iter().zip(&mut upper) {
            (*word, carry) = a.carrying_mul_add(b, *word, carry);
        }
        if let Some(word) = upper.next() {
            // The word above the partial sum is zero until here.
            *word = carry;
        }
    }
}

/// `value mod L`, by the method of Barrett with words of 64 bits: the quotient
/// taken from the upper words and [`RECIPROCAL`] is at most 2 too small.
fn reduce(value: &[u64; 8]) -> [u64; 4] {
    let mut product = [0; 10];
    add_product(&mut product, &value[3..], &RECIPROCAL);
    // The difference is below 3·L < 2^254, so the lower four words give it.
    let mut multiple = [0; 4];
    add_product(&mut multiple, &product[5..9], &L);
    let (rest, _) = subtract([value[0], value[1], value[2], value[3]], multiple);
    less_l(less_l(rest))
}

/// Subtracts `L` unless `value` is below it.
#[inline]
fn less_l(value: [u64; 4]) -> [u64; 4] {
    let (less, borrow) = subtract(value, L);
    let keep = black_box(0_u64.wrapping_sub(u64::from(borrow)));
    core::array::from_fn(|i| less[i] ^ (keep & (less[i] ^ value[i])))
}

/// A digest of 64 bytes, read as a little-endian integer, modulo `L`.
pub(crate) fn from_digest(digest: &[u8; 64]) -> [u64; 4] {
    let mut wide = [0; 8];
    for (word, bytes) in wide.iter_mut().zip(digest.as_chunks().0) {
        *word = u64::from_le_bytes(*bytes);
    }
    reduce(&wide)
}

/// `(a·b + c) mod L`. Each of the three has at most 255 bits.
pub(crate) fn mul_add(a: &[u64; 4], b: &[u64; 4], c: &[u64; 4]) -> [u64; 4] {
    let mut wide = [0; 8];
    add_product(&mut wide, a, b);
    let mut carry = false;
    for (i, word) in wide.iter_mut().enumerate() {
        let other = if i < 4 { c[i] } else { 0 };
        (*word, carry) = word.carrying_add(other, carry);
    }
    reduce(&wide)
}

/// Whether `value` is below `L`.
pub(crate) const fn is_reduced_public(value: [u64; 4]) -> bool {
    subtract(value, L).1
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oracle::{self, add_mod, mul_mod, numbers, order};

    #[test]
    fn the_constants_follow_from_their_definitions() {
        assert_eq!(L, order());
        // The reciprocal is 2^260 less the rest of 2^512 = q·L + r. As q·L ≡ −r
        // (mod 2^256), its lower words decide it together with r < L.
        assert_eq!(RECIPROCAL[4], 15);
        let rest = oracle::reduce(&[0, 0, 0, 0, 0, 0, 0, 0, 1], order());
        let mut product = [0; 9];
        add_product(&mut product, &RECIPROCAL, &L);
        let (low, _) = subtract([0; 4], rest);
        assert_eq!(product[..4], low);
        assert_eq!(product[4..], [u64::MAX, u64::MAX, u64::MAX, u64::MAX, 0]);
    }

    #[test]
    fn reduction_agrees_with_plain_arithmetic() {
        let numbers = numbers(20, 4);
        for low in &numbers {
            for high in &numbers {
                let mut digest = [0; 64];
                let words = low.iter().chain(high);
                for (bytes, word) in digest.as_chunks_mut::<8>().0.iter_mut().zip(words) {
                    bytes.copy_from_slice(&word.to_le_bytes());
                }
                let mut value = [0; 8];
                value[..4].copy_from_slice(low);
                value[4..].copy_from_slice(high);
                assert_eq!(from_digest(&digest), oracle::reduce(&value, order()));
            }
            assert_eq!(is_reduced_public(*low), oracle::less(*low, order()));
        }
    }

    /// The quotient of Barrett is too small by up to 2 near a multiple of `L`.
    #[test]
    fn reduction_is_exact_beside_multiples_of_the_order() {
        for factor in numbers(200, 5) {
            let mut multiple = [0; 8];
            add_product(&mut multiple, &factor, &L);
            assert_eq!(reduce(&multiple), [0; 4]);
            if let Some(low) = multiple[0].checked_sub(1) {
                multiple[0] = low;
                assert_eq!(reduce(&multiple), subtract(L, [1, 0, 0, 0]).0);
            }
        }
    }

    #[test]
    fn a_product_and_a_sum_agree_with_plain_arithmetic() {
        let numbers = numbers(12, 6).into_iter().map(|mut number| {
            number[3] &= u64::MAX >> 1;
            number
        });
        let numbers: std::vec::Vec<_> = numbers.collect();
        for a in &numbers {
            for b in &numbers {
                for c in numbers.iter().step_by(5) {
                    let product = mul_mod(*a, *b, order());
                    let expected = add_mod(product, oracle::reduce(c, order()), order());
                    assert_eq!(mul_add(a, b, c), expected);
                }
            }
        }
    }
}
