// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The keys, derived at compile time from one named constant.
//!
//! [`PHI`] is `⌊2^64/φ⌋`, the golden section of the 64-bit circle. A counter
//! `1, 2, …` is scaled by it and folded with it, rotated so that the two
//! operands differ. Each candidate is made odd and kept when its set bits are
//! evenly spread ([`acceptable`]) and it is new. The first [`KEY_COUNT`] kept
//! candidates are [`KEYS`]. The constant, the schedule and the acceptance rule
//! are the whole derivation, and a test derives the keys again. The value uses
//! every key but those with the numbers 7 to 14.

use crate::fold::fold;

/// `⌊2^64/φ⌋` where `φ = (1 + √5)/2`.
const PHI: u64 = thin_rust_mix::GOLDEN_GAMMA;

/// The number of keys.
const KEY_COUNT: usize = 44;

/// Whether `key` is a good multiplier: odd, with 28 to 36 set bits and 5 to 11
/// set bits in each 16-bit quarter, so that every region of an input reaches
/// many partial products.
const fn acceptable(key: u64) -> bool {
    if key & 1 == 0 || key.count_ones() < 28 || key.count_ones() > 36 {
        return false;
    }
    let mut quarter = 0;
    while quarter < 4 {
        let ones = ((key >> (16 * quarter)) & 0xffff).count_ones();
        if ones < 5 || ones > 11 {
            return false;
        }
        quarter += 1;
    }
    true
}

/// The candidate for `counter`, before acceptance.
const fn candidate(counter: u64) -> u64 {
    fold(counter.wrapping_mul(PHI), PHI.rotate_left(32)) | 1
}

const fn derive() -> [u64; KEY_COUNT] {
    let mut keys = [0; KEY_COUNT];
    let mut kept = 0;
    let mut counter = 0;
    while kept < KEY_COUNT {
        counter += 1;
        let key = candidate(counter);
        let mut fresh = acceptable(key);
        let mut earlier = 0;
        while fresh && earlier < kept {
            fresh = keys[earlier] != key;
            earlier += 1;
        }
        if fresh {
            keys[kept] = key;
            kept += 1;
        }
    }
    keys
}

/// Every key, in the order of derivation.
const KEYS: [u64; KEY_COUNT] = derive();

/// A block as its low and its high word.
pub(crate) type Pair = (u64, u64);

/// `N` blocks from pairs of keys, the key of the lower index as the low word.
const fn blocks<const N: usize>(first: usize) -> [Pair; N] {
    let mut blocks = [(0, 0); N];
    let mut index = 0;
    while index < N {
        let low = first + 2 * index;
        blocks[index] = (KEYS[low], KEYS[low + 1]);
        index += 1;
    }
    blocks
}

/// The first value of the accumulator of a short whole key.
pub(crate) const SEED: u64 = KEYS[0];
/// The multiplier of the word that meets the accumulator, and of a tag.
pub(crate) const K_A: u64 = KEYS[1];
/// The multiplier of the second word of a pair.
pub(crate) const K_B: u64 = KEYS[2];
/// The offset of the length term of a short whole key.
pub(crate) const LEN_X: u64 = KEYS[3];
/// The multiplier of the length.
pub(crate) const LEN_M: u64 = KEYS[4];
/// The offset before the last fold.
pub(crate) const FIN_X: u64 = KEYS[5];
/// The multiplier of the last fold.
pub(crate) const FIN_M: u64 = KEYS[6];
/// The offset of the second word of a pair.
pub(crate) const PAIR_X: u64 = KEYS[15];
/// The round keys of the four lanes. The first is also that of the state.
pub(crate) const LANE_KEY: [Pair; 4] = blocks(16);
/// The first values of the four lanes. The first is also that of the state.
pub(crate) const LANE_START: [Pair; 4] = blocks(24);
/// The round keys that join two lanes each.
pub(crate) const MERGE_KEY: [Pair; 2] = blocks(32);
/// The round keys of the last round of each lane. The first two are also those
/// of the finish.
pub(crate) const FINAL_KEY: [Pair; 4] = blocks(36);

#[cfg(test)]
mod tests {
    use std::vec::Vec;

    use super::{KEY_COUNT, KEYS, PHI, acceptable, candidate};

    #[test]
    fn phi_is_the_floor_of_two_to_the_64_over_the_golden_ratio() {
        // 1/φ is the positive root of x² + x = 1, and x² + x increases on
        // x > 0, so g = ⌊2^64/φ⌋ is the one g with
        // g² + g·2^64 < 2^128 ≤ (g + 1)² + (g + 1)·2^64.
        let g = u128::from(PHI);
        let below = (g * g).checked_add(g << 64);
        assert!(below.is_some(), "g² + g·2^64 must stay below 2^128");
        let above = ((g + 1) * (g + 1)).checked_add((g + 1) << 64);
        assert!(above.is_none(), "(g+1)² + (g+1)·2^64 must reach 2^128");
    }

    #[test]
    fn keys_are_the_first_acceptable_new_candidates() {
        let mut expected = Vec::with_capacity(KEY_COUNT);
        let mut counter = 0;
        while expected.len() < KEY_COUNT {
            counter += 1;
            let key = candidate(counter);
            if acceptable(key) && !expected.contains(&key) {
                expected.push(key);
            }
        }
        assert_eq!(KEYS.as_slice(), expected.as_slice());
    }
}
