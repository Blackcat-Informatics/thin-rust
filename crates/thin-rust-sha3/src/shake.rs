// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The two extendable-output functions (FIPS 202 §6.2).

use core::fmt;

use thin_rust_block::SecretArray;

use crate::keccak::{LANES, keccak_f1600};
use crate::sponge::{Sponge, extract};

/// An absorbing SHAKE state at the FIPS 202 security strength `SECURITY`
/// (128 or 256 bits), with no fixed output length.
///
/// [`finalize`](Self::finalize) consumes it, so that no input follows output.
/// No method allocates or panics. A clone continues from the same message on
/// its own. The state is overwritten on finalization and on drop.
///
/// FIPS 202 defines no other strength, and a sponge of one does not build:
///
/// ```compile_fail
/// let sponge = thin_rust_sha3::Shake::<192>::new();
/// ```
#[derive(Clone)]
pub struct Shake<const SECURITY: usize> {
    // The largest extendable-output rate is that of `Shake128`.
    sponge: Sponge<168>,
}

/// `SHAKE128` computes `KECCAK[256](M || 1111, d)` (FIPS 202 §6.2).
pub type Shake128 = Shake<128>;
/// `SHAKE256` computes `KECCAK[512](M || 1111, d)` (FIPS 202 §6.2).
pub type Shake256 = Shake<256>;

impl<const SECURITY: usize> Shake<SECURITY> {
    // FIPS 202 §6.2 and B.2 encode the suffix bits 1111 and the first bit
    // of the padding as 0x1f.
    const SUFFIX: u8 = 0x1f;

    /// The rate in bytes, the bytes that one run of the permutation takes in
    /// or gives out. Twice the security strength is reserved as capacity.
    pub const BLOCK_LEN: usize = 200 - SECURITY / 4;

    /// A sponge with nothing absorbed.
    #[must_use]
    pub const fn new() -> Self {
        const {
            assert!(
                SECURITY == 128 || SECURITY == 256,
                "FIPS 202 defines SHAKE at 128 and 256 bits only"
            );
        }
        Self {
            sponge: Sponge::new(),
        }
    }

    /// Absorbs the next bytes of the message. An empty slice changes nothing.
    pub fn update(&mut self, data: &[u8]) {
        self.sponge.absorb(Self::BLOCK_LEN, data);
    }

    /// Ends the message and returns the output stream at its first byte.
    #[must_use]
    pub fn finalize(mut self) -> ShakeReader<SECURITY> {
        self.finish()
    }

    /// The reader, with the absorbing state overwritten once it is copied.
    fn finish(&mut self) -> ShakeReader<SECURITY> {
        self.sponge.pad(Self::BLOCK_LEN, Self::SUFFIX);
        let reader = ShakeReader {
            state: self.sponge.lanes.clone(),
            position: 0,
        };
        self.sponge.clear();
        reader
    }

    /// Writes the first `out.len()` bytes and overwrites the state, even
    /// when `out` is empty. The next message starts empty, as with [`Self::new`].
    /// Use [`Self::finalize`] to keep reading the same stream.
    pub fn finalize_into_reset(&mut self, out: &mut [u8]) {
        self.sponge.pad(Self::BLOCK_LEN, Self::SUFFIX);
        ShakeReader::<SECURITY>::read(&mut self.sponge.lanes, 0, out);
        self.sponge.clear();
    }

    /// Writes the first `out.len()` output bytes for `data` into `out`.
    pub fn digest(data: &[u8], out: &mut [u8]) {
        let mut sponge = Self::new();
        sponge.update(data);
        sponge.finalize_into_reset(out);
    }
}

impl<const SECURITY: usize> Default for Shake<SECURITY> {
    fn default() -> Self {
        Self::new()
    }
}

/// Shows the strength alone, so that no message byte reaches a log.
impl<const SECURITY: usize> fmt::Debug for Shake<SECURITY> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Shake")
            .field("security_bits", &SECURITY)
            .finish_non_exhaustive()
    }
}

/// The output stream of a SHAKE function, made by [`Shake::finalize`].
///
/// Successive [`squeeze`](Self::squeeze) calls give the same bytes as one call
/// with their total length. A clone resumes at the same byte. The stream has
/// no end. The state is overwritten on drop.
#[derive(Clone)]
pub struct ShakeReader<const SECURITY: usize> {
    state: SecretArray<u64, LANES>,
    position: usize,
}

impl<const SECURITY: usize> ShakeReader<SECURITY> {
    /// Fills `out` with the next output bytes. It does not allocate or panic.
    /// An empty call does not advance the stream.
    #[inline]
    pub fn squeeze(&mut self, out: &mut [u8]) {
        self.position = Self::read(&mut self.state, self.position, out);
    }

    /// Reads from the given lanes and returns the next position in the rate.
    #[inline]
    fn read(state: &mut [u64; LANES], mut position: usize, out: &mut [u8]) -> usize {
        // Keep the caller's fixed width visible for short sampler reads.
        let available = Shake::<SECURITY>::BLOCK_LEN - position;
        if out.len() <= available {
            extract(state, position, out);
            return position + out.len();
        }

        let (first, rest) = out.split_at_mut(available);
        extract(state, position, first);
        // Each nonempty chunk needs one permutation. A read ending exactly
        // at a rate boundary leaves the next permutation pending.
        for block in rest.chunks_mut(Shake::<SECURITY>::BLOCK_LEN) {
            keccak_f1600(state);
            extract(state, 0, block);
            position = block.len();
        }
        position
    }
}

/// Shows the place in the current block alone, so that no output byte reaches
/// a log.
impl<const SECURITY: usize> fmt::Debug for ShakeReader<SECURITY> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ShakeReader")
            .field("position", &self.position)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::Shake;

    /// The absorbing state is zero once the reader has its copy, and the
    /// reader and its clone give the same stream.
    #[test]
    fn finalization_clears_the_absorbing_state() {
        for length in [0, 128, 135, 136, 137, 272, 289] {
            let mut sponge = Shake::<256>::new();
            sponge.update(&[0xa5; 289][..length]);
            let mut reader = sponge.finish();
            assert_eq!(*sponge.sponge.lanes, [0; 25]);
            let (block, filled) = sponge.sponge.buffer.block_mut(136);
            assert!(filled == 0 && block.iter().all(|&byte| byte == 0));
            assert!(reader.state.iter().any(|&lane| lane != 0));
            let mut copy = reader.clone();
            let mut out = [0; 417];
            let mut again = [0; 417];
            reader.squeeze(&mut out);
            copy.squeeze(&mut again);
            assert_eq!(out, again);
            sponge.update(&[0xa5; 289][..length]);
            sponge.finalize_into_reset(&mut again);
            assert_eq!(out, again);
            assert_eq!(*sponge.sponge.lanes, [0; 25]);
            let (block, filled) = sponge.sponge.buffer.block_mut(136);
            assert!(filled == 0 && block.iter().all(|&byte| byte == 0));
        }
    }

    /// Each field that holds message bytes or state overwrites itself when it
    /// is dropped, also in a value that was never finalized. A hasher holds
    /// the same sponge. The overwrite itself is tested in `thin-rust-block`.
    #[test]
    fn each_field_of_a_sponge_and_a_reader_is_guarded() {
        fn guarded<T>(_: &T) -> bool {
            core::mem::needs_drop::<T>()
        }
        let sponge = Shake::<128>::new();
        assert!(guarded(&sponge.sponge.lanes));
        assert!(guarded(&sponge.sponge.buffer));
        assert!(guarded(&sponge.finalize().state));
    }
}
