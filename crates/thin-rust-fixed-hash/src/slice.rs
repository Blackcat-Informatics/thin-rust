// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! From a slice of any length to two words.

use crate::fold::fold;
use crate::keys::{LANE_INIT, LANE_KEY};

/// Packs at most 16 bytes into two words, with no loss for one length.
///
/// 1 to 3 bytes give the first, middle and last byte; 4 to 8 the first and last
/// four; 9 to 16 the first and last eight. The two parts overlap where the
/// length is less than their sum. For one length every byte stands in at least
/// one place, so equal words mean equal bytes.
#[inline]
fn pack(bytes: &[u8]) -> (u64, u64) {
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
const fn words(bytes: [u8; 16]) -> (u64, u64) {
    let word = u128::from_le_bytes(bytes);
    (word as u64, (word >> 64) as u64)
}

#[inline]
fn step(lanes: &mut [u64; 4], block: &[u8; 32]) {
    for ((lane, word), key) in lanes.iter_mut().zip(block.as_chunks().0).zip(LANE_KEY) {
        *lane = fold(*lane ^ u64::from_le_bytes(*word), key);
    }
}

/// Compresses a slice to two words. The caller mixes in the length, which the
/// overlap of the parts leaves open.
///
/// * At most 16 bytes are packed.
/// * For 17 to 32 bytes, two folds mix the first sixteen bytes, and two words
///   bring in the last sixteen. The two rotations differ, so that bytes in both
///   parts do not cancel.
/// * A longer slice runs through four lanes, each of which folds one word of
///   every block of 32 bytes with its own key. The last block is the last 32
///   bytes and overlaps the one before where the length is no multiple of 32.
///
/// `progress` hears the size of each block before its bytes are read.
#[inline]
pub(crate) fn try_compress<E>(
    bytes: &[u8],
    progress: &mut (impl FnMut(u64) -> Result<(), E> + ?Sized),
) -> Result<(u64, u64), E> {
    let len = bytes.len();
    if len <= 16 {
        progress(len as u64)?;
        Ok(pack(bytes))
    } else if len <= 32
        && let (Some(head), Some(tail)) = (bytes.first_chunk(), bytes.last_chunk())
    {
        progress(32)?;
        let (head, tail) = (words(*head), words(*tail));
        Ok((
            fold(LANE_INIT[0] ^ head.0, LANE_KEY[0]) ^ (LANE_INIT[2] ^ tail.0).rotate_left(17),
            fold(LANE_INIT[1] ^ head.1, LANE_KEY[1]) ^ (LANE_INIT[3] ^ tail.1).rotate_left(43),
        ))
    } else {
        let mut lanes = LANE_INIT;
        for block in bytes[..len - 1].as_chunks().0 {
            progress(32)?;
            step(&mut lanes, block);
        }
        if let Some(last) = bytes.last_chunk() {
            progress(32)?;
            step(&mut lanes, last);
        }
        Ok((lanes[0] ^ lanes[2], lanes[1] ^ lanes[3]))
    }
}
