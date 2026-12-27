// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! What every form of GCM (NIST SP 800-38D) and GCM-SIV (RFC 8452) shares: the
//! numbers of blocks, counters and lengths.
//!
//! A block is the little-endian number of its bytes, and a hash is an element of the
//! field of POLYVAL. The constant parameter `SIV` states how a block becomes an element
//! and where its counter stands: as it is and in the first four bytes, little-endian,
//! for GCM-SIV, and with reversed bytes and in the last four, big-endian, for GCM.
//!
//! The parameter `HASH` states what counter mode does with the text besides.

/// Counter mode hashes nothing.
pub(crate) const NOTHING: u8 = 0;
/// Counter mode hashes the text before it works on it.
pub(crate) const INPUT: u8 = 1;
/// Counter mode hashes the text that it leaves.
pub(crate) const OUTPUT: u8 = 2;

/// The bit that every counter block of GCM-SIV has and no input of its tag.
pub(crate) const TOP: u128 = 1 << 127;

/// The element that a block stands for.
#[inline]
pub(crate) const fn element<const SIV: bool>(block: u128) -> u128 {
    if SIV { block } else { block.swap_bytes() }
}

/// The element of the last block that is hashed: the lengths in bits. The limits of
/// both modes keep each below 2⁶⁴.
#[inline]
pub(crate) const fn lengths<const SIV: bool>(aad: usize, text: usize) -> u128 {
    let (aad, text) = ((aad as u128) << 3, (text as u128) << 3);
    if SIV {
        text << 64 | aad
    } else {
        aad << 64 | text
    }
}

/// The number of a nonce, with zeros behind it.
#[inline]
pub(crate) fn number(nonce: &[u8; 12]) -> u128 {
    read(nonce)
}

/// The number of up to 16 bytes, with zeros behind them.
///
/// Two loads that overlap take the place of a copy, so the bytes stay in registers. The
/// branches depend on the length alone.
#[inline]
pub(crate) fn read(bytes: &[u8]) -> u128 {
    let len = bytes.len();
    if let (Some(start), Some(end)) = (bytes.first_chunk::<8>(), bytes.last_chunk::<8>()) {
        let (start, end) = (u64::from_le_bytes(*start), u64::from_le_bytes(*end));
        u128::from(start) | u128::from(end) << (8 * (len - 8))
    } else if let (Some(start), Some(end)) = (bytes.first_chunk::<4>(), bytes.last_chunk::<4>()) {
        let (start, end) = (u32::from_le_bytes(*start), u32::from_le_bytes(*end));
        u128::from(start) | u128::from(end) << (8 * (len - 4))
    } else {
        let join = |all, &byte| all << 8 | u128::from(byte);
        bytes.iter().rev().fold(0, join)
    }
}

/// Writes the first bytes of a block, at most 16.
#[inline]
#[expect(clippy::cast_possible_truncation, reason = "each cast takes one part")]
pub(crate) fn write(block: u128, bytes: &mut [u8]) {
    let len = bytes.len();
    if let Some(start) = bytes.first_chunk_mut::<8>() {
        *start = (block as u64).to_le_bytes();
        if let Some(end) = bytes.last_chunk_mut() {
            *end = ((block >> (8 * (len - 8))) as u64).to_le_bytes();
        }
    } else if let Some(start) = bytes.first_chunk_mut::<4>() {
        *start = (block as u32).to_le_bytes();
        if let Some(end) = bytes.last_chunk_mut() {
            *end = ((block >> (8 * (len - 4))) as u32).to_le_bytes();
        }
    } else {
        for (place, byte) in bytes.iter_mut().enumerate() {
            *byte = (block >> (8 * place)) as u8;
        }
    }
}

/// The first `len` bytes of a block, fewer than 16, with zeros behind them.
#[inline]
pub(crate) const fn start(block: u128, len: usize) -> u128 {
    block & ((1 << (8 * len)) - 1)
}
