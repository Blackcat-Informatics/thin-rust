// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The hasher.

use core::fmt;

use thin_rust_block::BlockBuffer;

use crate::backend::Sha1Backend;
use crate::kernel::{self, Blocks};
use crate::portable::{self, INITIAL};

/// A streaming SHA-1 hasher.
///
/// However the message is split over the calls of [`update`](Self::update),
/// the digest is that of [`digest`](Self::digest) for the whole. No method
/// allocates or panics.
///
/// The specification defines SHA-1 for a message shorter than 2^61 bytes. The
/// hasher counts that far on every target, and past it the count wraps.
///
/// The bytes of an incomplete block are overwritten once they are used and on
/// drop. The hash state is not.
///
/// SHA-1 is not collision resistant: use it where a format or protocol names
/// it, not to authenticate data that someone else chooses.
///
/// ```
/// use thin_rust_sha1::Sha1;
///
/// let mut hasher = Sha1::new();
/// hasher.update(b"ab");
/// hasher.update(b"c");
/// assert_eq!(hasher.finalize(), Sha1::digest(b"abc"));
/// ```
#[derive(Clone)]
pub struct Sha1 {
    state: [u32; 5],
    buffer: BlockBuffer<{ Sha1::BLOCK_LEN }>,
    /// The message length in bytes, modulo 2^64.
    bytes: u64,
    blocks: Blocks,
}

impl Sha1 {
    /// The length of the digest in bytes.
    pub const OUTPUT_LEN: usize = 20;

    /// The length of a block in bytes, the unit of work.
    pub const BLOCK_LEN: usize = 64;

    /// A hasher with nothing absorbed, on [`Sha1Backend::selected`].
    #[must_use]
    pub fn new() -> Self {
        Self::on(kernel::blocks(Sha1Backend::selected()).unwrap_or(portable::compress))
    }

    /// A hasher on the named path. `None` when this build and processor cannot
    /// run it.
    #[must_use]
    pub fn with_backend(backend: Sha1Backend) -> Option<Self> {
        kernel::blocks(backend).map(Self::on)
    }

    const fn on(blocks: Blocks) -> Self {
        Self {
            state: INITIAL,
            buffer: BlockBuffer::new(),
            bytes: 0,
            blocks,
        }
    }

    /// The digest of one byte slice.
    #[must_use]
    pub fn digest(data: &[u8]) -> [u8; Self::OUTPUT_LEN] {
        let mut hasher = Self::new();
        hasher.update(data);
        hasher.finalize()
    }

    /// [`digest`](Self::digest) on the named path. `None` when this build and
    /// processor cannot run it.
    #[must_use]
    pub fn digest_with_backend(
        backend: Sha1Backend,
        data: &[u8],
    ) -> Option<[u8; Self::OUTPUT_LEN]> {
        Self::with_backend(backend).map(|mut hasher| {
            hasher.update(data);
            hasher.finalize()
        })
    }

    /// Absorbs the next bytes of the message.
    pub fn update(&mut self, data: &[u8]) {
        self.bytes = self.bytes.wrapping_add(data.len() as u64);
        let (state, blocks) = (&mut self.state, self.blocks);
        self.buffer.absorb(data, |whole| blocks(state, whole));
    }

    /// The digest of the whole message.
    #[must_use]
    pub fn finalize(mut self) -> [u8; Self::OUTPUT_LEN] {
        self.finish()
    }

    /// The digest of everything absorbed since the last reset. The hasher
    /// starts anew on the same path.
    pub fn finalize_reset(&mut self) -> [u8; Self::OUTPUT_LEN] {
        let digest = self.finish();
        self.reset();
        digest
    }

    /// Discards everything absorbed and returns to the initial state. The
    /// hasher keeps its execution path.
    pub fn reset(&mut self) {
        self.state = INITIAL;
        self.buffer.clear();
        self.bytes = 0;
    }

    fn finish(&mut self) -> [u8; Self::OUTPUT_LEN] {
        // FIPS 180-4 §5.1.1: the length in bits.
        let bits = self.bytes.wrapping_mul(8);
        let (state, blocks) = (&mut self.state, self.blocks);
        self.buffer
            .finish(&bits.to_be_bytes(), |whole| blocks(state, whole));
        let mut out = [0; Self::OUTPUT_LEN];
        for (bytes, word) in out.as_chunks_mut::<4>().0.iter_mut().zip(self.state) {
            *bytes = word.to_be_bytes();
        }
        out
    }
}

impl Default for Sha1 {
    fn default() -> Self {
        Self::new()
    }
}

/// Shows the name alone, so that no message byte reaches a log.
impl fmt::Debug for Sha1 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Sha1").finish_non_exhaustive()
    }
}
