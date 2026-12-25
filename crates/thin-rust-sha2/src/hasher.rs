// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The four hashers.

use core::fmt;

use crate::backend::{Sha256Backend, Sha512Backend};
use crate::block::{BlockBuffer, length_block, pad};
use crate::digest::Digest;
use crate::kernel::{self, Sha256Blocks, Sha512Blocks};
use crate::portable::{IV224, IV256, IV384, IV512};
use crate::secret::SecretBytes;

macro_rules! hasher {
    ($name:ident, $label:literal, $word:ty, $word_len:literal, $count:ty, $limit:literal,
     $block:literal, $out:literal, $iv:ident, $backend:ident, $blocks:ident, $path:ident) => {
        #[doc = concat!("A streaming ", $label, " hasher.")]
        ///
        /// However the message is split over the calls of
        /// [`update`](Self::update), the digest is that of
        /// [`digest`](Self::digest) for the whole. No method allocates. The
        /// one that panics is [`Digest::finalize_reset`], on an output shorter
        /// than [`OUTPUT_LEN`](Self::OUTPUT_LEN).
        ///
        #[doc = concat!("The specification defines ", $label, " for a message shorter than ", $limit)]
        /// bytes. The hasher counts that far on every target, and past it the
        /// count wraps.
        ///
        /// The bytes of an incomplete block are overwritten once they are used
        /// and on drop. The hash state is not.
        #[derive(Clone)]
        pub struct $name {
            state: [$word; 8],
            buffer: BlockBuffer<$block>,
            bytes: $count,
            blocks: $blocks,
        }

        impl $name {
            /// The length of the digest in bytes.
            pub const OUTPUT_LEN: usize = $out;

            /// The length of a block in bytes, the unit of work.
            pub const BLOCK_LEN: usize = $block;

            #[doc = concat!("A hasher with nothing absorbed, on [`", stringify!($backend), "::selected`].")]
            #[must_use]
            pub fn new() -> Self {
                Self::on($backend::selected_blocks())
            }

            /// A hasher on the named path. `None` when this build and
            /// processor cannot run it.
            #[must_use]
            pub fn with_backend(backend: $backend) -> Option<Self> {
                kernel::$path(backend).map(Self::on)
            }

            const fn on(blocks: $blocks) -> Self {
                Self {
                    state: $iv,
                    buffer: BlockBuffer::new(),
                    bytes: 0,
                    blocks,
                }
            }

            /// The digest of one byte slice. The whole blocks are read where
            /// they lie.
            #[must_use]
            pub fn digest(data: &[u8]) -> [u8; $out] {
                Self::digest_on($backend::selected_blocks(), data)
            }

            /// [`digest`](Self::digest) on the named path. `None` when this
            /// build and processor cannot run it.
            #[must_use]
            pub fn digest_with_backend(backend: $backend, data: &[u8]) -> Option<[u8; $out]> {
                kernel::$path(backend).map(|blocks| Self::digest_on(blocks, data))
            }

            fn digest_on(blocks: $blocks, data: &[u8]) -> [u8; $out] {
                let (whole, rest) = data.split_at(data.len() - data.len() % $block);
                let length = (data.len() as $count).wrapping_mul(8).to_be_bytes();
                let mut state = $iv;
                if rest.len() < $block - length.len() {
                    let mut tail = SecretBytes::<$block>::new();
                    tail[..rest.len()].copy_from_slice(rest);
                    pad(&mut tail[..], rest.len(), &length);
                    blocks(&mut state, whole, &tail[..]);
                } else {
                    let mut tail = SecretBytes::<{ 2 * $block }>::new();
                    tail[..rest.len()].copy_from_slice(rest);
                    pad(&mut tail[..$block], rest.len(), &length);
                    length_block(&mut tail[$block..], &length);
                    blocks(&mut state, whole, &tail[..]);
                }
                Self::output(state)
            }

            /// Absorbs the next bytes of the message.
            pub fn update(&mut self, data: &[u8]) {
                self.bytes = self.bytes.wrapping_add(data.len() as $count);
                let (state, blocks) = (&mut self.state, self.blocks);
                self.buffer.absorb(data, |whole| blocks(state, whole, &[]));
            }

            /// The digest of the whole message.
            #[must_use]
            pub fn finalize(mut self) -> [u8; $out] {
                self.finish()
            }

            fn finish(&mut self) -> [u8; $out] {
                let length = self.bytes.wrapping_mul(8).to_be_bytes();
                let (state, blocks) = (&mut self.state, self.blocks);
                self.buffer.finish(&length, |whole| blocks(state, whole, &[]));
                Self::output(*state)
            }

            /// The leading words of the state, all of them but for SHA-224 and
            /// SHA-384 (FIPS 180-4 §6.3 and §6.5).
            fn output(state: [$word; 8]) -> [u8; $out] {
                let mut out = [0; $out];
                for (bytes, word) in out.as_chunks_mut::<$word_len>().0.iter_mut().zip(state) {
                    *bytes = word.to_be_bytes();
                }
                out
            }
        }

        impl Default for $name {
            fn default() -> Self {
                Self::new()
            }
        }

        /// Shows the name alone, so that no message byte reaches a log.
        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.debug_struct(stringify!($name)).finish_non_exhaustive()
            }
        }

        impl Digest for $name {
            fn output_len(&self) -> usize {
                $out
            }

            fn update(&mut self, data: &[u8]) {
                Self::update(self, data);
            }

            fn finalize_reset(&mut self, out: &mut [u8]) -> usize {
                let out = &mut out[..$out];
                out.copy_from_slice(&self.finish());
                self.reset();
                $out
            }

            fn reset(&mut self) {
                self.state = $iv;
                self.buffer.clear();
                self.bytes = 0;
            }
        }
    };
}

hasher!(
    Sha224,
    "SHA-224",
    u32,
    4,
    u64,
    "2^61",
    64,
    28,
    IV224,
    Sha256Backend,
    Sha256Blocks,
    sha256
);
hasher!(
    Sha256,
    "SHA-256",
    u32,
    4,
    u64,
    "2^61",
    64,
    32,
    IV256,
    Sha256Backend,
    Sha256Blocks,
    sha256
);
hasher!(
    Sha384,
    "SHA-384",
    u64,
    8,
    u128,
    "2^125",
    128,
    48,
    IV384,
    Sha512Backend,
    Sha512Blocks,
    sha512
);
hasher!(
    Sha512,
    "SHA-512",
    u64,
    8,
    u128,
    "2^125",
    128,
    64,
    IV512,
    Sha512Backend,
    Sha512Blocks,
    sha512
);
