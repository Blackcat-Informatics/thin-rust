// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The four hash functions (FIPS 202 §6.1).

use core::fmt;

use crate::sponge::{Sponge, extract};

/// A streaming SHA-3 hasher with a digest of `OUT` bytes: one of
/// [`Sha3_224`], [`Sha3_256`], [`Sha3_384`] and [`Sha3_512`].
///
/// However the message is split over the calls of [`update`](Self::update),
/// the digest is that of [`digest`](Self::digest) for the whole. No method
/// allocates or panics. A clone continues from the same message on its own.
/// The state is overwritten when the digest is read and on drop, as the
/// crate's section on secrets states.
///
/// FIPS 202 defines no other length, and a hasher of one does not build:
///
/// ```compile_fail
/// let hasher = thin_rust_sha3::Sha3::<20>::new();
/// ```
#[derive(Clone)]
pub struct Sha3<const OUT: usize> {
    // The largest fixed-output rate is that of `Sha3_224`.
    sponge: Sponge<144>,
}

/// SHA3-224: `KECCAK[448](M || 01, 224)`.
pub type Sha3_224 = Sha3<28>;
/// SHA3-256: `KECCAK[512](M || 01, 256)`.
pub type Sha3_256 = Sha3<32>;
/// SHA3-384: `KECCAK[768](M || 01, 384)`.
pub type Sha3_384 = Sha3<48>;
/// SHA3-512: `KECCAK[1024](M || 01, 512)`.
pub type Sha3_512 = Sha3<64>;

impl<const OUT: usize> Sha3<OUT> {
    /// The length of the digest in bytes.
    pub const OUTPUT_LEN: usize = OUT;

    /// The rate in bytes, the message bytes that one run of the permutation
    /// takes in. The capacity is twice the digest length, and rate plus
    /// capacity is the state of 200 bytes.
    pub const BLOCK_LEN: usize = 200 - 2 * OUT;

    /// A hasher with nothing absorbed.
    #[must_use]
    pub const fn new() -> Self {
        const {
            assert!(
                OUT == 28 || OUT == 32 || OUT == 48 || OUT == 64,
                "FIPS 202 defines SHA-3 hash functions of 28, 32, 48 and 64 bytes only"
            );
        }
        Self {
            sponge: Sponge::new(),
        }
    }

    /// The digest of one byte slice.
    #[must_use]
    pub fn digest(data: &[u8]) -> [u8; OUT] {
        let mut hasher = Self::new();
        hasher.update(data);
        hasher.finalize_reset()
    }

    /// Absorbs the next bytes of the message.
    pub fn update(&mut self, data: &[u8]) {
        self.sponge.absorb(Self::BLOCK_LEN, data);
    }

    /// The digest of the whole message.
    #[must_use]
    pub fn finalize(mut self) -> [u8; OUT] {
        self.finalize_reset()
    }

    /// Returns the digest and overwrites the state. The next message starts
    /// empty, as with [`Self::new`].
    #[must_use]
    pub fn finalize_reset(&mut self) -> [u8; OUT] {
        // FIPS 202 §6.1 and B.2 encode the suffix bits 01 and the first bit of
        // the padding as 0x06.
        self.sponge.pad(Self::BLOCK_LEN, 0x06);
        // Every digest length is below its rate, so one block holds it. The
        // bytes go from the state straight to the result.
        let mut out = [0; OUT];
        extract(&self.sponge.lanes, 0, &mut out);
        self.sponge.clear();
        out
    }
}

impl<const OUT: usize> Default for Sha3<OUT> {
    fn default() -> Self {
        Self::new()
    }
}

/// Shows the length alone, so that no message byte reaches a log.
impl<const OUT: usize> fmt::Debug for Sha3<OUT> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Sha3")
            .field("output_bits", &(OUT * 8))
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::Sha3_256;

    #[test]
    fn finalization_clears_the_state() {
        let mut hasher = Sha3_256::new();
        hasher.update(&[0xa5; 137]);
        let digest = hasher.finalize_reset();
        assert_eq!(*hasher.sponge.lanes, [0; 25]);
        let (block, filled) = hasher.sponge.buffer.block_mut(Sha3_256::BLOCK_LEN);
        assert!(filled == 0 && block.iter().all(|&byte| byte == 0));
        assert_eq!(digest, Sha3_256::digest(&[0xa5; 137]));
    }
}
