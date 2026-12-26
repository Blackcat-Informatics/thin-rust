// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The sponge construction (FIPS 202 §4) on whole bytes. FIPS 202 B.1 orders
//! bytes from least to most significant in each lane.

use thin_rust_block::{BlockBuffer, SecretArray};

use crate::keccak::{LANES, keccak_f1600};

/// The largest rate in bytes, that of `SHAKE128`.
pub(crate) const MAX_RATE: usize = 168;

/// A sponge that is taking its message in. The rate is passed to each call and
/// is the same for the life of a sponge: a whole number of lanes, at most
/// [`MAX_RATE`] bytes. The state and the incomplete block are overwritten on
/// drop.
#[derive(Clone)]
pub(crate) struct Sponge {
    pub(crate) lanes: SecretArray<u64, LANES>,
    pub(crate) buffer: BlockBuffer<MAX_RATE>,
}

impl Sponge {
    pub(crate) const fn new() -> Self {
        Self {
            lanes: SecretArray::from_array([0; LANES]),
            buffer: BlockBuffer::new(),
        }
    }

    /// Adds `data` to the message.
    #[inline]
    pub(crate) fn absorb(&mut self, rate: usize, data: &[u8]) {
        let lanes = &mut self.lanes;
        self.buffer
            .absorb_within(rate, data, |blocks| absorb_blocks(lanes, rate, blocks));
    }

    /// Ends the message with the delimited suffix of a FIPS 202 function and
    /// `pad10*1`. The state then holds the first output block, and takes no
    /// further input.
    pub(crate) fn pad(&mut self, rate: usize, suffix: u8) {
        let (block, filled) = self.buffer.block_mut(rate);
        // The suffix and the last bit of the padding share a byte when the
        // message leaves one byte of the block free.
        block[filled] = suffix;
        block[rate - 1] |= 0x80;
        absorb_blocks(&mut self.lanes, rate, block);
        self.buffer.clear();
    }

    /// Overwrites the state at its last use. [`pad`](Self::pad) has already
    /// overwritten the block.
    pub(crate) fn clear(&mut self) {
        self.lanes.clear();
    }
}

/// Adds each block of `rate` bytes to the leading lanes by exclusive or and
/// permutes the state.
fn absorb_blocks(state: &mut [u64; LANES], rate: usize, blocks: &[u8]) {
    for block in blocks.chunks_exact(rate) {
        for (lane, bytes) in state.iter_mut().zip(block.as_chunks::<8>().0) {
            *lane ^= u64::from_le_bytes(*bytes);
        }
        keccak_f1600(state);
    }
}

/// Copies the bytes of the state from byte `start` on into `out`. The caller
/// bounds `out` to the current rate.
#[inline]
pub(crate) fn extract(state: &[u64; LANES], start: usize, out: &mut [u8]) {
    // Small sampler reads can straddle two lanes. Extract only the requested
    // bytes without materializing either lane in an owned scratch array.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the low byte of the shifted lane is the byte that is wanted"
    )]
    let write_bytes = |offset: usize, bytes: &mut [u8]| {
        for (index, byte) in bytes.iter_mut().enumerate() {
            let pos = offset + index;
            *byte = (state[pos / 8] >> (8 * (pos % 8))) as u8;
        }
    };
    if out.len() <= 8 {
        // A single aligned lane needs neither edge handling nor a copy loop.
        if let Some(lane) = out.as_mut_array::<8>()
            && start.is_multiple_of(8)
        {
            *lane = state[start / 8].to_le_bytes();
        } else {
            write_bytes(start, out);
        }
        return;
    }

    let aligned = start.next_multiple_of(8);
    let (head, rest) = out.split_at_mut(aligned - start);
    let (whole, tail) = rest.as_chunks_mut::<8>();
    write_bytes(start, head);
    let first = aligned / 8;
    let lanes = &state[first..first + whole.len()];
    for (dest, lane) in whole.iter_mut().zip(lanes) {
        *dest = lane.to_le_bytes();
    }
    write_bytes(aligned + 8 * whole.len(), tail);
}
