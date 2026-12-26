// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The sponge construction (FIPS 202 §4) on whole bytes. Input is added to the
//! state where it arrives, so no block of the message is buffered. FIPS 202
//! B.1 orders bytes from least to most significant in each lane.

use crate::keccak::{LANES, keccak_f1600};

/// A sponge that is taking its message in. The rate is passed to each call and
/// is the same for the life of a sponge: a whole number of lanes below the
/// width of the state.
#[derive(Clone)]
pub(crate) struct Sponge {
    lanes: [u64; LANES],
    /// The bytes of the current block already added, fewer than the rate.
    filled: usize,
}

impl Sponge {
    pub(crate) const fn new() -> Self {
        Self {
            lanes: [0; LANES],
            filled: 0,
        }
    }

    /// Adds `data` to the message.
    #[inline]
    pub(crate) fn absorb(&mut self, rate: usize, mut data: &[u8]) {
        // A caller that feeds one byte at a time: one addition to one lane,
        // without the lengths that a slice of any size works out.
        if let &[byte] = data {
            self.lanes[self.filled / 8] ^= u64::from(byte) << (8 * (self.filled % 8));
            self.filled += 1;
            if self.filled == rate {
                keccak_f1600(&mut self.lanes);
                self.filled = 0;
            }
            return;
        }
        if self.filled > 0 {
            let (head, rest) = data.split_at((rate - self.filled).min(data.len()));
            add(&mut self.lanes, self.filled, head);
            self.filled += head.len();
            if self.filled < rate {
                return;
            }
            keccak_f1600(&mut self.lanes);
            data = rest;
        }
        let mut blocks = data.chunks_exact(rate);
        for block in &mut blocks {
            add(&mut self.lanes, 0, block);
            keccak_f1600(&mut self.lanes);
        }
        let tail = blocks.remainder();
        add(&mut self.lanes, 0, tail);
        self.filled = tail.len();
    }

    /// Ends the message with the delimited suffix of a FIPS 202 function and
    /// `pad10*1`, and returns the state that holds the first output block.
    pub(crate) fn finish(mut self, rate: usize, suffix: u8) -> [u64; LANES] {
        // The suffix and the last bit of the padding share a byte when the
        // message leaves one byte of the block free.
        add(&mut self.lanes, self.filled, &[suffix]);
        add(&mut self.lanes, rate - 1, &[0x80]);
        keccak_f1600(&mut self.lanes);
        self.lanes
    }
}

/// Adds `data` to the state from byte `start` on, by exclusive or. The data
/// ends within the state. The bytes of a part of a lane are gathered in a
/// register, so that the state takes one store for each lane.
#[inline]
fn add(lanes: &mut [u64; LANES], start: usize, mut data: &[u8]) {
    let offset = start % 8;
    if offset != 0 {
        let (head, rest) = data.split_at((8 - offset).min(data.len()));
        lanes[start / 8] ^= gather(head) << (8 * offset);
        data = rest;
    }
    // A lane boundary, unless nothing is left.
    let first = start.div_ceil(8);
    let (whole, tail) = data.as_chunks::<8>();
    for (lane, bytes) in lanes[first..].iter_mut().zip(whole) {
        *lane ^= u64::from_le_bytes(*bytes);
    }
    if !tail.is_empty() {
        lanes[first + whole.len()] ^= gather(tail);
    }
}

/// At most eight bytes as the low bytes of a lane, the first one lowest.
/// Four bytes and more are two loads that may overlap, and fewer are three
/// bytes that may be the same one. A byte that is read twice lands on its own
/// place both times.
#[inline]
fn gather(bytes: &[u8]) -> u64 {
    let len = bytes.len();
    if let (Some(low), Some(high)) = (bytes.first_chunk::<4>(), bytes.last_chunk::<4>()) {
        u64::from(u32::from_le_bytes(*low))
            | u64::from(u32::from_le_bytes(*high)) << (8 * (len - 4))
    } else if len == 0 {
        0
    } else {
        u64::from(bytes[0])
            | u64::from(bytes[len / 2]) << (8 * (len / 2))
            | u64::from(bytes[len - 1]) << (8 * (len - 1))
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
