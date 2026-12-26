// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The hasher.

use core::fmt;

use thin_rust_block::BlockBuffer;

use crate::compress::{BLOCK_LEN, INITIAL, compress};

/// A streaming MD5 hasher.
///
/// However the message is split over the calls of [`update`](Self::update),
/// the digest is that of [`digest`](Self::digest) for the whole. No method
/// allocates or panics. A clone continues from the same message on its own.
///
/// The specification takes the length of the message in bits modulo 2^64. The
/// hasher counts that far on every target.
///
/// The bytes of an incomplete block are overwritten once they are used and on
/// drop. The hash state is not.
///
/// MD5 is broken for security: use it where a format or protocol names it, not
/// to authenticate or identify data that someone else chooses.
///
/// ```
/// use thin_rust_md5::Md5;
///
/// let mut hasher = Md5::new();
/// hasher.update(b"ab");
/// hasher.update(b"c");
/// assert_eq!(hasher.finalize(), Md5::digest(b"abc"));
/// ```
#[derive(Clone)]
pub struct Md5 {
    state: [u32; 4],
    buffer: BlockBuffer<BLOCK_LEN>,
    /// The message length in bytes, modulo 2^64.
    length: u64,
}

impl Md5 {
    /// The length of the digest in bytes.
    pub const OUTPUT_LEN: usize = 16;

    /// The length of a block in bytes, the unit of work.
    pub const BLOCK_LEN: usize = BLOCK_LEN;

    /// A hasher with nothing absorbed.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            state: INITIAL,
            buffer: BlockBuffer::new(),
            length: 0,
        }
    }

    /// The digest of one byte slice.
    #[must_use]
    pub fn digest(data: &[u8]) -> [u8; Self::OUTPUT_LEN] {
        let mut hasher = Self::new();
        hasher.update(data);
        hasher.finalize()
    }

    /// Absorbs the next bytes of the message.
    #[inline]
    pub fn update(&mut self, data: &[u8]) {
        self.length = self.length.wrapping_add(data.len() as u64);
        let state = &mut self.state;
        self.buffer.absorb(data, |blocks| compress(state, blocks));
    }

    /// The digest of the whole message.
    #[must_use]
    pub fn finalize(mut self) -> [u8; Self::OUTPUT_LEN] {
        self.finish()
    }

    /// The digest of everything absorbed since the last reset. The hasher
    /// starts anew.
    pub fn finalize_reset(&mut self) -> [u8; Self::OUTPUT_LEN] {
        let digest = self.finish();
        self.reset();
        digest
    }

    /// Discards everything absorbed and returns to the initial state.
    pub fn reset(&mut self) {
        *self = Self::new();
    }

    #[inline]
    fn finish(&mut self) -> [u8; Self::OUTPUT_LEN] {
        // RFC 1321 §3.2: the bit length, low-order word (and byte) first.
        let bits = self.length.wrapping_mul(8);
        let state = &mut self.state;
        self.buffer
            .finish(&bits.to_le_bytes(), |block| compress(state, block));
        let mut out = [0; Self::OUTPUT_LEN];
        for (bytes, word) in out.as_chunks_mut::<4>().0.iter_mut().zip(self.state) {
            *bytes = word.to_le_bytes();
        }
        out
    }
}

impl Default for Md5 {
    fn default() -> Self {
        Self::new()
    }
}

/// Shows the name alone, so that no message byte reaches a log.
impl fmt::Debug for Md5 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Md5").finish_non_exhaustive()
    }
}
