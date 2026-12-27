// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! From at most 16 bytes to two words.

/// Packs at most 16 bytes into two words, with no loss for one length.
///
/// 1 to 3 bytes give the first, middle and last byte; 4 to 8 the first and last
/// four; 9 to 16 the first and last eight. The two parts overlap where the
/// length is less than their sum. For one length every byte stands in at least
/// one place, so equal words mean equal bytes.
#[inline]
pub(crate) fn pack(bytes: &[u8]) -> (u64, u64) {
    if bytes.len() > 8
        && let (Some(first), Some(last)) = (bytes.first_chunk::<8>(), bytes.last_chunk::<8>())
    {
        (u64::from_le_bytes(*first), u64::from_le_bytes(*last))
    } else if let (Some(first), Some(last)) = (bytes.first_chunk::<4>(), bytes.last_chunk::<4>()) {
        let (first, last) = (u32::from_le_bytes(*first), u32::from_le_bytes(*last));
        (u64::from(first) | (u64::from(last) << 32), 0)
    } else if let (Some(first), Some(middle), Some(last)) =
        (bytes.first(), bytes.get(bytes.len() / 2), bytes.last())
    {
        let (first, middle, last) = (u64::from(*first), u64::from(*middle), u64::from(*last));
        (first | (middle << 8) | (last << 16), 0)
    } else {
        (0, 0)
    }
}

/// The low and the high word of 16 bytes.
#[inline]
#[expect(clippy::cast_possible_truncation, reason = "the low half is meant")]
pub(crate) const fn words(bytes: [u8; 16]) -> (u64, u64) {
    let word = u128::from_le_bytes(bytes);
    (word as u64, (word >> 64) as u64)
}
