// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Shortest paths over literals and matches priced by the fixed codes.

use alloc::vec;
use alloc::vec::Vec;

use super::{
    DIST_EXTRA, Deflater, FIXED_LITLEN_LENGTHS, LENGTH_CODE, LENGTH_EXTRA, Level, MAX_MATCH,
    MIN_MATCH, WINDOW, WMASK, common_prefix_len, compress, distance_code, hash4,
};

/// Compresses a raw stream for storage using the shorter of two encodings.
///
/// The first uses [`Level::BEST`]. The second searches up to 4096 candidates
/// per position and minimizes fixed-code bit costs within each 32 KiB span.
/// The final block choices include dynamic codes and stored blocks. The
/// result never exceeds the level 9 length. This is a bounded search,
/// without a guarantee of global optimality.
///
/// The extra pass holds the level 9 result, a second output, one encoder
/// and eight bytes per position in the span plus its endpoint.
///
/// # Panics
///
/// If either encoded length would exceed `isize::MAX`.
#[must_use]
pub fn compress_dense(data: &[u8]) -> Vec<u8> {
    let best = compress(data, Level::BEST);
    if data.len() < MIN_MATCH + 1 {
        return best;
    }
    let mut encoder = Deflater::new(Level::BEST);
    encoder.prev.resize(WINDOW, 0);
    let mut path = vec![Step::UNREACHED; data.len().min(WINDOW) + 1];
    for (block, bytes) in data.chunks(WINDOW).enumerate() {
        let start = block * WINDOW;
        let history = &data[start.saturating_sub(WINDOW)..start];
        encoder.win.clear();
        encoder.win.extend_from_slice(history);
        encoder.win.extend_from_slice(bytes);
        encoder.block_start = history.len();
        encoder.covered = history.len();
        encoder.seg_pos = history.len();
        let path = &mut path[..=bytes.len()];
        path.fill(Step::UNREACHED);
        encoder.price_span(history.len(), path);
        encoder.emit_path(path);
        encoder.flush_block(encoder.tokens.len(), start + bytes.len() == data.len());
        if encoder.writer.out.len() >= best.len() {
            return best;
        }
    }
    encoder.writer.align();
    if encoder.writer.out.len() < best.len() {
        encoder.writer.out
    } else {
        best
    }
}

#[derive(Clone, Copy)]
struct Step {
    bits: u32,
    length: u16,
    distance: u16,
}

impl Step {
    const UNREACHED: Self = Self {
        bits: u32::MAX,
        length: 0,
        distance: 0,
    };

    fn offer(&mut self, bits: u32, length: usize, distance: usize) {
        if bits < self.bits {
            *self = Self {
                bits,
                length: length as u16,
                distance: distance as u16,
            };
        }
    }
}

impl Deflater {
    fn price_span(&mut self, start: usize, path: &mut [Step]) {
        self.head.fill(u32::MAX);
        path[0].bits = 0;
        for (p, &byte) in self.win.iter().enumerate() {
            let input = &self.win[p..];
            let mut candidate = if let [a, b, c, ..] = *input {
                let slot = &mut self.head[hash4([a, b, c, 0])];
                let previous = core::mem::replace(slot, p as u32);
                self.prev[p & WMASK] = previous;
                previous as usize
            } else {
                usize::MAX
            };
            if p < start {
                continue;
            }
            let i = p - start;
            let cost = path[i].bits;
            path[i + 1].offer(
                cost + u32::from(FIXED_LITLEN_LENGTHS[usize::from(byte)]),
                1,
                0,
            );
            let max = input.len().min(MAX_MATCH);
            let mut reached = MIN_MATCH - 1;
            // Nearer distances never cost more with fixed codes. A farther
            // match need only offer lengths that no nearer one covered.
            for _ in 0..self.params.max_chain {
                if candidate >= p || p - candidate > WINDOW || reached >= max {
                    break;
                }
                let distance = p - candidate;
                if self.win[candidate + reached] == input[reached] {
                    let end =
                        common_prefix_len(&input[..max], &self.win[candidate..candidate + max]);
                    if end > reached {
                        let base = cost + 5 + u32::from(DIST_EXTRA[distance_code(distance as u32)]);
                        for len in reached + 1..=end {
                            let code = usize::from(LENGTH_CODE[len - MIN_MATCH]);
                            let bits =
                                u32::from(FIXED_LITLEN_LENGTHS[257 + code] + LENGTH_EXTRA[code]);
                            path[i + len].offer(base + bits, len, distance);
                        }
                        reached = end;
                    }
                }
                if distance == WINDOW {
                    break;
                }
                candidate = self.prev[candidate & WMASK] as usize;
            }
        }
    }

    fn emit_path(&mut self, path: &mut [Step]) {
        // Turn predecessor edges into forward edges in the same storage.
        let mut i = path.len() - 1;
        let mut edge = path[i];
        while i != 0 {
            i -= usize::from(edge.length);
            core::mem::swap(&mut path[i], &mut edge);
        }
        while i < path.len() - 1 {
            let step = path[i];
            if step.distance == 0 {
                self.emit_literal(self.win[self.covered]);
            } else {
                self.emit_match(u32::from(step.length), u32::from(step.distance));
            }
            i += usize::from(step.length);
        }
    }
}
