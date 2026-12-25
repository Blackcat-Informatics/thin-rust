// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Padding (FIPS 180-4 §5.1) and the buffer for a partial block.

use crate::secret::SecretBytes;

/// Pads the block that holds the last `filled` bytes of the message with the
/// marker, zeros and the encoded bit length. `true` when the length did not
/// fit, so that it goes to the end of a further block ([`length_block`]).
#[inline]
pub(crate) fn pad(block: &mut [u8], filled: usize, length: &[u8]) -> bool {
    debug_assert!(length.len() < block.len() && filled < block.len());
    let length_start = block.len() - length.len();
    block[filled] = 0x80;
    if filled >= length_start {
        block[filled + 1..].fill(0);
        true
    } else {
        block[filled + 1..length_start].fill(0);
        block[length_start..].copy_from_slice(length);
        false
    }
}

/// Fills a block that holds no message byte with zeros and the bit length.
#[inline]
pub(crate) fn length_block(block: &mut [u8], length: &[u8]) {
    let length_start = block.len() - length.len();
    block[..length_start].fill(0);
    block[length_start..].copy_from_slice(length);
}

/// The bytes of a partial block between two `update` calls. `N` is the length
/// of a block.
#[derive(Clone)]
pub(crate) struct BlockBuffer<const N: usize> {
    bytes: SecretBytes<N>,
    filled: usize,
}

impl<const N: usize> BlockBuffer<N> {
    pub(crate) const fn new() -> Self {
        Self {
            bytes: SecretBytes::new(),
            filled: 0,
        }
    }

    /// Hands `blocks` every run of whole blocks in order, each as one slice,
    /// and keeps the remainder.
    #[inline]
    pub(crate) fn absorb(&mut self, mut data: &[u8], mut blocks: impl FnMut(&[u8])) {
        debug_assert!(self.filled < N);
        if self.filled > 0 {
            let take = (N - self.filled).min(data.len());
            self.bytes[self.filled..self.filled + take].copy_from_slice(&data[..take]);
            self.filled += take;
            data = &data[take..];
            if self.filled < N {
                return;
            }
            blocks(&self.bytes[..]);
            self.clear();
        }
        let whole = data.len() - data.len() % N;
        if whole > 0 {
            blocks(&data[..whole]);
        }
        let rest = &data[whole..];
        self.bytes[..rest.len()].copy_from_slice(rest);
        self.filled = rest.len();
    }

    /// Hands `blocks` the padding with the rest of the message, and empties
    /// the buffer.
    #[inline]
    pub(crate) fn finish(&mut self, length: &[u8], mut blocks: impl FnMut(&[u8])) {
        if pad(&mut self.bytes[..], self.filled, length) {
            blocks(&self.bytes[..]);
            length_block(&mut self.bytes[..], length);
        }
        blocks(&self.bytes[..]);
        self.clear();
    }

    /// Overwrites the whole storage, the bytes past the filled part included.
    pub(crate) fn clear(&mut self) {
        self.bytes.clear();
        self.filled = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::BlockBuffer;

    /// The storage is zero once its bytes went to the compression function,
    /// after a full block and after the padding.
    #[test]
    fn consumed_bytes_leave_the_whole_buffer_zero() {
        let mut buffer = BlockBuffer::<64>::new();
        buffer.absorb(&[0xa5; 60], |_| unreachable!("the block is partial"));
        assert_eq!(&buffer.bytes[..60], &[0xa5; 60]);
        let mut blocks = 0;
        buffer.absorb(&[0x5a; 4], |_| blocks += 1);
        assert_eq!((*buffer.bytes, buffer.filled), ([0; 64], 0));
        buffer.absorb(&[0x7f; 63], |_| unreachable!("the block is partial"));
        buffer.finish(&[0x33; 8], |_| blocks += 1);
        assert_eq!((*buffer.bytes, buffer.filled), ([0; 64], 0));
        assert_eq!(blocks, 3);
    }
}
