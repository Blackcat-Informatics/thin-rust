// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Find the first matching byte in a borrowed slice without allocating.

#![forbid(unsafe_code)]
#![no_std]

const WORD_BYTES: usize = size_of::<u64>();
const WORDS_PER_BLOCK: usize = 4;
const BLOCK_BYTES: usize = WORDS_PER_BLOCK * WORD_BYTES;
const HIGH_BITS: u64 = u64::from_le_bytes([0x80; WORD_BYTES]);
const LOW_BITS: u64 = !HIGH_BITS;

// Adding 0x7f to each masked byte sets its high bit exactly when the
// original low seven bits contain a one. Each sum fits in its own byte.
#[inline]
fn zero_bytes(word: u64) -> u64 {
    !(((word & LOW_BITS) + LOW_BITS) | word) & HIGH_BITS
}

#[inline(never)]
fn find_block<const TWO: bool>(input: &[u8], first: u8, second: u8) -> Option<usize> {
    let first_word = u64::from_le_bytes([first; WORD_BYTES]);
    let second_word = u64::from_le_bytes([second; WORD_BYTES]);
    let (blocks, tail) = input.as_chunks::<BLOCK_BYTES>();
    for (index, block) in blocks.iter().enumerate() {
        let mut masks = [0; WORDS_PER_BLOCK];
        for (bytes, mask) in block.as_chunks::<WORD_BYTES>().0.iter().zip(&mut masks) {
            let word = u64::from_le_bytes(*bytes);
            *mask = zero_bytes(word ^ first_word);
            if TWO {
                *mask |= zero_bytes(word ^ second_word);
            }
        }
        // Only locate the first matching word after the block reports a hit.
        if masks.iter().copied().fold(0, |all, mask| all | mask) != 0 {
            let offset = masks.iter().position(|&mask| mask != 0)?;
            // Little-endian loads put the first input byte in the low lane.
            let lane = masks[offset].trailing_zeros() as usize / 8;
            return Some(index * BLOCK_BYTES + offset * WORD_BYTES + lane);
        }
    }
    tail.iter()
        .position(|&byte| byte == first || (TWO && byte == second))
        .map(|offset| input.len() - tail.len() + offset)
}

/// Returns the zero-based offset of the first occurrence of `needle` in `input`.
///
/// Returns `None` if the slice is empty or contains no occurrence.
#[must_use]
#[inline]
pub fn find_byte(input: &[u8], needle: u8) -> Option<usize> {
    if input.len() < BLOCK_BYTES {
        input.iter().position(|&byte| byte == needle)
    } else {
        find_block::<false>(input, needle, 0)
    }
}

/// Returns the zero-based offset of the first occurrence of either needle in `input`.
///
/// The order of the needles has no effect. They may be equal. Returns `None`
/// if the slice is empty or contains neither needle.
#[must_use]
#[inline]
pub fn find_byte2(input: &[u8], first: u8, second: u8) -> Option<usize> {
    if input.len() < BLOCK_BYTES {
        input
            .iter()
            .position(|&byte| byte == first || byte == second)
    } else {
        find_block::<true>(input, first, second)
    }
}

/// Returns the zero-based offset of the first member of `members` in `input`.
///
/// `members[usize::from(byte)]` is true exactly for bytes in the class.
/// Returns `None` if the slice is empty or contains no member.
#[must_use]
#[inline]
pub fn find_byte_in(input: &[u8], members: &[bool; 256]) -> Option<usize> {
    input.iter().position(|&byte| members[usize::from(byte)])
}

/// Find the first byte equal to either needle or strictly below `below`.
/// Return its zero-based offset, or `None` if every byte is outside the set.
/// A zero threshold admits only the two needles.
#[must_use]
#[inline]
pub fn find_byte2_or_below(input: &[u8], first: u8, second: u8, below: u8) -> Option<usize> {
    let mut offset = 0;
    for block in input.as_chunks::<BLOCK_BYTES>().0 {
        // Reduce a whole block before locating the lane. Evaluating every
        // predicate lets the compiler use parallel byte comparisons.
        let mut found = false;
        for &byte in block {
            found |= byte < below;
            found |= byte == first;
            found |= byte == second;
        }
        if found {
            break;
        }
        offset += BLOCK_BYTES;
    }
    input[offset..]
        .iter()
        .position(|&byte| byte < below || byte == first || byte == second)
        .map(|i| offset + i)
}
