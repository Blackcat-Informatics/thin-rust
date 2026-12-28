// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The partial block of a hash function: its buffer, the padding of a
//! Merkle–Damgård hash and storage that is overwritten when it is no longer
//! used.
//!
//! A hash function of this kind, such as SHA-1 or SHA-2 (FIPS 180-4 §5.1 and
//! §6), runs a compression function over whole blocks. The message arrives in
//! parts of any length, and its end is padded with the byte `0x80`, zeros and
//! the encoded length of the message.
//!
//! | Operation | Items |
//! |---|---|
//! | keep the partial block of a stream | [`BlockBuffer`] |
//! | keep it for a block length known as a value | [`BlockBuffer::absorb_within`], [`BlockBuffer::block_mut`] |
//! | pad a block that the caller holds | [`pad`], [`length_block`] |
//! | hold message bytes and overwrite them on drop | [`SecretBytes`] |
//! | hold words made from them under the same rule | [`SecretArray`] |
//!
//! ```
//! use thin_rust_block::BlockBuffer;
//!
//! let mut blocks = Vec::new();
//! let mut buffer = BlockBuffer::<64>::new();
//! buffer.absorb(b"abc", |whole| blocks.extend_from_slice(whole));
//! assert!(blocks.is_empty());
//! buffer.finish(&24_u64.to_be_bytes(), |whole| blocks.extend_from_slice(whole));
//! assert_eq!(blocks.len(), 64);
//! assert_eq!(blocks[..4], *b"abc\x80");
//! assert_eq!(blocks[63], 24);
//! ```
//!
//! The crate links `core` only, depends on nothing and allocates nothing. It
//! computes no hash: the compression function and the encoding of the length
//! belong to the caller.

#![forbid(unsafe_code)]
#![no_std]

#[cfg(test)]
extern crate std;

mod secret;

use core::fmt;

pub use secret::{SecretArray, SecretBytes};

/// Pads the block that holds the last `filled` bytes of the message with the
/// marker byte `0x80`, zeros and `length`, the encoded length of the message.
///
/// `true` when `length` does not fit behind the marker. The block then holds
/// the message bytes, the marker and zeros, and the caller compresses it and
/// puts `length` in a further block with [`length_block`]. A `length` as long
/// as `block` is allowed and always takes a further block.
///
/// # Panics
///
/// When `filled` is not less than the length of `block`, or `length` is longer
/// than `block`.
#[inline]
pub fn pad(block: &mut [u8], filled: usize, length: &[u8]) -> bool {
    assert!(
        length.len() <= block.len(),
        "the length field is longer than the block"
    );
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

/// Fills a block that holds no message byte with zeros and, at its end,
/// `length`, the encoded length of the message.
///
/// # Panics
///
/// When `length` is longer than `block`.
#[inline]
pub fn length_block(block: &mut [u8], length: &[u8]) {
    let length_start = block.len() - length.len();
    block[..length_start].fill(0);
    block[length_start..].copy_from_slice(length);
}

/// A runtime block width or a length field does not fit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FinishError {
    /// The width is zero, exceeds capacity or leaves no space for the marker.
    InvalidWidth,
    /// The encoded length exceeds the chosen width.
    LengthTooLong,
}

impl fmt::Display for FinishError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidWidth => {
                "the block width must exceed the buffered length and fit the buffer"
            }
            Self::LengthTooLong => "the length field is longer than the block",
        })
    }
}

impl core::error::Error for FinishError {}

/// The bytes of an incomplete block between two parts of a message. `N` is the
/// longest block in bytes that the buffer takes and is not zero.
///
/// [`absorb`](Self::absorb) and [`finish`](Self::finish) work on blocks of `N`
/// bytes. A function whose block length is known only as a value, such as the
/// rate of a sponge, uses [`absorb_within`](Self::absorb_within) and
/// [`block_mut`](Self::block_mut) with that length, the same one in every call
/// until the buffer is cleared.
///
/// The buffer holds less than one block between two calls. Its storage is a
/// [`SecretBytes`], so its bytes are overwritten once they are used and on
/// drop. A clone holds a copy of the bytes under the same rule. No method
/// allocates.
#[derive(Clone)]
pub struct BlockBuffer<const N: usize> {
    bytes: SecretBytes<N>,
    filled: usize,
}

impl<const N: usize> BlockBuffer<N> {
    /// An empty buffer.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            bytes: SecretBytes::new(),
            filled: 0,
        }
    }

    /// Takes the next bytes of the message. Hands `blocks` every whole block
    /// that they complete, in order, in slices whose length is a multiple of
    /// `N`, and keeps the remainder. Whole blocks of `data` are handed over
    /// where they lie.
    ///
    /// # Panics
    ///
    /// When `N` is zero, or when `blocks` panics.
    #[inline]
    pub fn absorb(&mut self, data: &[u8], blocks: impl FnMut(&[u8])) {
        self.absorb_within(N, data, blocks);
    }

    /// Absorb borrowed fragments in order, keeping an incomplete block
    /// across fragment and call boundaries. Return the byte count of the
    /// fragments modulo 2^64, for hashes with a wrapping length field.
    ///
    /// # Panics
    /// As in [`Self::absorb`] for each fragment.
    #[inline]
    pub fn absorb_parts<'a>(
        &mut self,
        parts: impl IntoIterator<Item = &'a [u8]>,
        mut blocks: impl FnMut(&[u8]),
    ) -> u64 {
        let mut bytes = 0_u64;
        for part in parts {
            self.absorb(part, &mut blocks);
            bytes = bytes.wrapping_add(part.len() as u64);
        }
        bytes
    }

    /// [`absorb`](Self::absorb) with blocks of `len` bytes.
    ///
    /// # Panics
    ///
    /// When `len` is zero or longer than `N`, when the buffer holds `len` bytes
    /// or more, or when `blocks` panics.
    #[inline]
    pub fn absorb_within(&mut self, len: usize, mut data: &[u8], mut blocks: impl FnMut(&[u8])) {
        self.check_block(len);
        if self.filled > 0 {
            let take = (len - self.filled).min(data.len());
            self.bytes[self.filled..self.filled + take].copy_from_slice(&data[..take]);
            self.filled += take;
            data = &data[take..];
            if self.filled < len {
                return;
            }
            blocks(&self.bytes[..len]);
            self.clear();
        }
        let whole = data.len() - data.len() % len;
        if whole > 0 {
            blocks(&data[..whole]);
        }
        let rest = &data[whole..];
        self.bytes[..rest.len()].copy_from_slice(rest);
        self.filled = rest.len();
    }

    /// The first `len` bytes of the storage and the count of message bytes at
    /// their start, for a caller that pads the last block itself. The bytes
    /// behind the count are zero. The caller ends with [`clear`](Self::clear).
    ///
    /// # Panics
    ///
    /// When `len` is zero or longer than `N`, or when the buffer holds `len`
    /// bytes or more.
    #[inline]
    pub fn block_mut(&mut self, len: usize) -> (&mut [u8], usize) {
        self.check_block(len);
        (&mut self.bytes[..len], self.filled)
    }

    /// The number of unconsumed message bytes in the partial block.
    #[must_use]
    pub const fn buffered_len(&self) -> usize {
        self.filled
    }

    /// Refuses a block length that the storage or the bytes held do not fit.
    #[inline]
    fn check_block(&self, len: usize) {
        assert!(len <= N, "the block is longer than the buffer");
        // No count is below zero, so a length of zero fails here too.
        assert!(
            self.filled < len,
            "the block has no room behind the bytes held"
        );
    }

    /// Hands `blocks` the rest of the message with its padding ([`pad`]), in
    /// one block or two calls of one block each, and empties the buffer.
    ///
    /// # Panics
    ///
    /// When `N` is zero, `length` is longer than `N`, or `blocks` panics.
    #[inline]
    pub fn finish(&mut self, length: &[u8], blocks: impl FnMut(&[u8])) {
        self.finish_within(N, length, blocks);
    }

    /// Finish as in [`Self::finish`] at the width used by [`Self::absorb_within`].
    /// Each call of `blocks` receives exactly `len` bytes. Clears all storage.
    ///
    /// # Panics
    /// Panics if `len` exceeds capacity or does not exceed the buffered byte
    /// count, if `length` is longer than `len`, or if the callback panics.
    #[inline]
    pub fn finish_within(&mut self, len: usize, length: &[u8], blocks: impl FnMut(&[u8])) {
        let (block, filled) = self.block_mut(len);
        Self::emit(block, filled, length, blocks);
        self.clear();
    }

    /// Finish at a runtime width, clearing all storage on success.
    ///
    /// # Errors
    /// Returns [`FinishError::InvalidWidth`] unless `buffered_len() < len <= N`,
    /// then [`FinishError::LengthTooLong`] if the field exceeds `len`.
    /// On error the buffer is unchanged and the callback never runs.
    ///
    /// # Panics
    /// Propagates a panic from `blocks`.
    #[inline]
    pub fn try_finish_within(
        &mut self,
        len: usize,
        length: &[u8],
        blocks: impl FnMut(&[u8]),
    ) -> Result<(), FinishError> {
        if len > N || self.filled >= len {
            return Err(FinishError::InvalidWidth);
        }
        if length.len() > len {
            return Err(FinishError::LengthTooLong);
        }
        self.finish_within(len, length, blocks);
        Ok(())
    }

    #[inline]
    fn emit(block: &mut [u8], filled: usize, length: &[u8], mut blocks: impl FnMut(&[u8])) {
        if pad(block, filled, length) {
            blocks(block);
            length_block(block, length);
        }
        blocks(block);
    }

    /// Discards the bytes held and overwrites the whole storage, the bytes past
    /// the filled part included.
    pub fn clear(&mut self) {
        self.bytes.clear();
        self.filled = 0;
    }
}

impl<const N: usize> Default for BlockBuffer<N> {
    fn default() -> Self {
        Self::new()
    }
}

/// Shows no byte of the message and not the count of bytes held.
impl<const N: usize> fmt::Debug for BlockBuffer<N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("BlockBuffer { .. }")
    }
}

/// Compiles the examples of the README as documentation tests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeExamples;

#[cfg(test)]
mod tests {
    use super::{BlockBuffer, length_block, pad};

    #[test]
    fn runtime_padding_preflights_the_entire_operation() {
        use super::FinishError;
        let mut buffer = BlockBuffer::<8>::new();
        buffer.absorb_within(4, b"ab", |_| unreachable!());
        for width in [0, 2, 9] {
            assert_eq!(
                buffer.try_finish_within(width, &[], |_| unreachable!()),
                Err(FinishError::InvalidWidth)
            );
        }
        assert_eq!(
            buffer.try_finish_within(4, &[0; 5], |_| unreachable!()),
            Err(FinishError::LengthTooLong)
        );
        assert_eq!(buffer.buffered_len(), 2);
        let mut output = std::vec::Vec::new();
        buffer
            .try_finish_within(4, &[0, 16], |block| output.push(block.to_vec()))
            .unwrap();
        assert_eq!(output, [[b'a', b'b', 128, 0], [0, 0, 0, 16]]);
        assert_eq!((*buffer.bytes, buffer.buffered_len()), ([0; 8], 0));
        for data in [b"".as_slice(), b"a", b"ab", b"abc"] {
            let mut fixed = BlockBuffer::<4>::new();
            let mut expected = std::vec::Vec::new();
            fixed.absorb(data, |_| unreachable!());
            fixed.finish(&[0, 1], |b| expected.push(b.to_vec()));
            buffer.absorb_within(4, data, |_| unreachable!());
            output.clear();
            buffer.finish_within(4, &[0, 1], |b| output.push(b.to_vec()));
            assert_eq!(output, expected);
        }
    }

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

    /// A block shorter than the storage is handed over at its own length, and
    /// the padding of a caller sees zeros behind the bytes held.
    #[test]
    fn a_block_shorter_than_the_storage_keeps_its_own_length() {
        let mut buffer = BlockBuffer::<16>::new();
        let mut handed = std::vec::Vec::new();
        buffer.absorb_within(4, &[1, 2, 3], |_| unreachable!("the block is partial"));
        let input = [4, 5, 6, 7, 8, 9, 10];
        buffer.absorb_within(4, &input, |blocks| {
            if !handed.is_empty() {
                assert!(core::ptr::eq(blocks.as_ptr(), input[1..5].as_ptr()));
            }
            handed.push(blocks.to_vec());
        });
        assert_eq!(handed, [std::vec![1, 2, 3, 4], std::vec![5, 6, 7, 8]]);
        let (block, filled) = buffer.block_mut(4);
        assert_eq!((&*block, filled), (&[9, 10, 0, 0][..], 2));
    }

    #[test]
    #[should_panic(expected = "longer than the buffer")]
    fn absorbing_refuses_a_block_longer_than_the_buffer() {
        BlockBuffer::<16>::new().absorb_within(17, &[1], |_| {});
    }

    /// Without the refusal the bytes held past the shorter block would be lost.
    #[test]
    #[should_panic(expected = "no room behind the bytes held")]
    fn absorbing_refuses_a_block_that_the_bytes_held_fill() {
        let mut buffer = BlockBuffer::<16>::new();
        buffer.absorb_within(16, &[1; 8], |_| {});
        buffer.absorb_within(8, &[2], |_| {});
    }

    #[test]
    #[should_panic(expected = "no room behind the bytes held")]
    fn a_block_to_pad_has_room_behind_the_bytes_held() {
        let mut buffer = BlockBuffer::<16>::new();
        buffer.absorb_within(16, &[1; 8], |_| {});
        let _ = buffer.block_mut(8);
    }

    #[test]
    #[should_panic(expected = "no room behind the bytes held")]
    fn a_block_to_pad_is_not_empty() {
        let _ = BlockBuffer::<16>::new().block_mut(0);
    }

    /// The longest length field fills a whole block, behind the block of the
    /// marker.
    #[test]
    fn a_length_field_as_long_as_the_block_takes_a_further_block() {
        let mut block = [1; 8];
        assert!(pad(&mut block, 0, &[9; 8]));
        assert_eq!(block, [0x80, 0, 0, 0, 0, 0, 0, 0]);
        length_block(&mut block, &[9; 8]);
        assert_eq!(block, [9; 8]);
    }
}
