// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The field of 2¹²⁸ elements of POLYVAL (RFC 8452, section 3), which also serves
//! GHASH (NIST SP 800-38D, section 6.4).
//!
//! An element is a `u128` whose bit `i` is the coefficient of `xⁱ`, modulo
//! `P = x¹²⁸ + x¹²⁷ + x¹²⁶ + x¹²¹ + 1`. The hash multiplies with
//! `dot(a, b) = a b x⁻¹²⁸`.
//!
//! RFC 8452, appendix A, states GHASH through POLYVAL: reverse the bytes of every
//! block, multiply the reversed key by `x`, and reverse the bytes of the result.
//! [`ghash_key`] is that multiplication.

use core::array::from_fn;

use thin_rust_block::SecretArray;

/// The product of a reversed GHASH key and `x`.
#[inline]
pub(crate) const fn ghash_key(reversed: u128) -> u128 {
    // `x¹²⁸` is `x¹²⁷ + x¹²⁶ + x¹²¹ + 1`.
    const FOLD: u128 = 0xc200_0000_0000_0000_0000_0000_0000_0001;
    let carry = (reversed >> 127).wrapping_neg();
    reversed << 1 ^ carry & FOLD
}

/// The two halves of an element and their sum.
#[inline]
#[expect(clippy::cast_possible_truncation, reason = "each cast takes one half")]
const fn halves(element: u128) -> [u64; 3] {
    let (low, high) = (element as u64, (element >> 64) as u64);
    [low, high, low ^ high]
}

/// The low 64 bits of the product of two polynomials over GF(2).
///
/// Each factor splits into four parts with every fourth bit. In an integer
/// product of two parts, place `4 k + c` counts the pairs of bits that meet there.
/// That is at most 16, and only the places from 60 on reach 16, whose carry leaves
/// the word. Every other count stays below 16 and fits into its place and the
/// three empty ones above it. So the lowest bit of each count is the wanted
/// coefficient, and a mask takes it.
#[inline]
const fn multiply_low(a: u64, b: u64) -> u64 {
    const PART: u64 = 0x1111_1111_1111_1111;
    let [a0, a1, a2, a3] = [a & PART, a & PART << 1, a & PART << 2, a & PART << 3];
    let [b0, b1, b2, b3] = [b & PART, b & PART << 1, b & PART << 2, b & PART << 3];
    let c0 = a0.wrapping_mul(b0) ^ a1.wrapping_mul(b3) ^ a2.wrapping_mul(b2) ^ a3.wrapping_mul(b1);
    let c1 = a0.wrapping_mul(b1) ^ a1.wrapping_mul(b0) ^ a2.wrapping_mul(b3) ^ a3.wrapping_mul(b2);
    let c2 = a0.wrapping_mul(b2) ^ a1.wrapping_mul(b1) ^ a2.wrapping_mul(b0) ^ a3.wrapping_mul(b3);
    let c3 = a0.wrapping_mul(b3) ^ a1.wrapping_mul(b2) ^ a2.wrapping_mul(b1) ^ a3.wrapping_mul(b0);
    c0 & PART | c1 & PART << 1 | c2 & PART << 2 | c3 & PART << 3
}

/// A hash key: its halves and their sum, and the same three with their bits in
/// reverse order.
#[derive(Default)]
pub(crate) struct HashKey(SecretArray<u64, 6>);

impl HashKey {
    /// Prepares a key in the place where it stays.
    pub(crate) fn prepare(&mut self, key: u128) {
        let (plain, reversed) = self.0.split_at_mut(3);
        for ((plain, reversed), half) in plain.iter_mut().zip(reversed).zip(halves(key)) {
            (*plain, *reversed) = (half, half.reverse_bits());
        }
    }

    /// `dot(element, key)`.
    ///
    /// Three products of halves make the whole product. The high half of each is
    /// the low half of the product of the reversed factors, reversed.
    #[inline]
    pub(crate) fn dot(&self, element: u128) -> u128 {
        let parts = halves(element);
        let [first, second] = [parts[0].reverse_bits(), parts[1].reverse_bits()];
        let reversed = [first, second, first ^ second];
        let [low, high, sum]: [u128; 3] = from_fn(|i| {
            let lower = multiply_low(parts[i], self.0[i]);
            let upper = multiply_low(reversed[i], self.0[i + 3]).reverse_bits() >> 1;
            u128::from(upper) << 64 | u128::from(lower)
        });
        let middle = low ^ high ^ sum;
        reduce(low ^ middle << 64, high ^ middle >> 64)
    }
}

/// The element `(low + high x¹²⁸) x⁻¹²⁸`.
///
/// Adding `w P` clears a low word `w`. With `P = 1 + x⁶⁴ q + x¹²⁸` and
/// `q = x⁶³ + x⁶² + x⁵⁷`, that adds `w q` one word further up and `w` two words up.
/// Two such steps clear the low half.
#[inline]
#[expect(clippy::cast_possible_truncation, reason = "each cast takes one word")]
const fn reduce(low: u128, high: u128) -> u128 {
    #[inline]
    const fn times_q(word: u64) -> u128 {
        let word = word as u128;
        word << 63 ^ word << 62 ^ word << 57
    }
    let first = low as u64;
    let upper = low >> 64 ^ times_q(first) ^ (first as u128) << 64;
    let second = upper as u64;
    high ^ upper >> 64 ^ times_q(second) ^ (second as u128) << 64
}

#[cfg(test)]
mod tests {
    use thin_rust_testkit::rng::Xoshiro256;

    use super::{HashKey, ghash_key};

    fn key(key: u128) -> HashKey {
        let mut made = HashKey::default();
        made.prepare(key);
        made
    }

    /// The element of a printed block, whose first byte is the highest here.
    fn element(hex: u128) -> u128 {
        hex.swap_bytes()
    }

    /// RFC 8452, section 7 and appendix A.
    #[test]
    fn the_products_are_those_of_the_standard() {
        let a = element(0x66e9_4bd4_ef8a_2c3b_884c_fa59_ca34_2b2e);
        let b = element(0xff00_0000_0000_0000_0000_0000_0000_0000);
        let dot = element(0xebe5_6340_1e7e_91ea_3ad6_426b_8140_c394);
        assert_eq!(key(b).dot(a), dot);
        assert_eq!(key(a).dot(b), dot);

        // The worked example, once as POLYVAL and once as GHASH.
        let hash_key = 0x2562_9347_5892_4276_1d31_f826_ba4b_757b;
        let first = 0x4f4f_9566_8c83_dfb6_4017_62bb_2d01_a262;
        let second = 0xd1a2_4ddd_2721_d006_bbe4_5f20_d3c9_f362;
        let polyval = key(element(hash_key));
        let hash = polyval.dot(polyval.dot(element(first)) ^ element(second));
        assert_eq!(hash, element(0xf7a3_b47b_8461_19fa_e5b7_866c_f5e5_b77e));
        let ghash = ghash_key(hash_key);
        assert_eq!(ghash, element(0xf6ea_9674_4df0_633a_ec84_24b1_8e26_c54a));
        let ghash = key(ghash);
        let hash = ghash.dot(ghash.dot(first) ^ second);
        assert_eq!(hash, 0xbd9b_3997_0467_31fb_9625_1b91_f9c9_9d7a);
    }

    /// `dot(a, b) x¹²⁸` is `a b`, one bit after the other.
    #[test]
    fn a_product_is_the_one_of_its_definition() {
        let shifted = |element: u128, count: u8| (0..count).fold(element, |e, _| ghash_key(e));
        let mut rng = Xoshiro256::from_seed(0x646f_7421);
        let mut next = || u128::from(rng.next_u64()) << 64 | u128::from(rng.next_u64());
        let pairs = core::array::from_fn::<_, 32, _>(|_| (next(), next()));
        for (a, b) in pairs.into_iter().chain([(u128::MAX, u128::MAX)]) {
            let sum = (0..128)
                .filter(|&bit| b >> bit & 1 == 1)
                .fold(0, |sum, bit| sum ^ shifted(a, bit));
            assert_eq!(shifted(key(b).dot(a), 128), sum);
        }
    }
}
