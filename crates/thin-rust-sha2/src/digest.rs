// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The streaming interface that every hasher of the crate has.

/// The longest output of a [`Digest`] in this crate, that of SHA-512: a buffer
/// of this length takes the result of each.
pub const MAX_OUTPUT_LEN: usize = 64;

/// A streaming hash function, usable as `&mut dyn Digest` by a caller that
/// picks the width at run time.
///
/// Each hasher also has inherent `update` and `finalize` methods and the
/// one-shot function `digest`, which give the same results. No method
/// allocates.
///
/// ```
/// use thin_rust_sha2::{Digest, MAX_OUTPUT_LEN, Sha224, Sha256, Sha384, Sha512};
///
/// let widths: [&mut dyn Digest; 4] =
///     [&mut Sha224::new(), &mut Sha256::new(), &mut Sha384::new(), &mut Sha512::new()];
/// for (hasher, len) in widths.into_iter().zip([28, 32, 48, 64]) {
///     hasher.update(b"a");
///     hasher.update(b"bc");
///     let mut out = [0; MAX_OUTPUT_LEN];
///     assert_eq!(hasher.finalize_reset(&mut out), len);
///     assert_eq!(hasher.output_len(), len);
/// }
/// ```
pub trait Digest {
    /// The number of bytes that [`finalize_reset`](Self::finalize_reset)
    /// writes.
    fn output_len(&self) -> usize;

    /// Absorbs the next bytes of the message.
    fn update(&mut self, data: &[u8]);

    /// Writes the digest of everything absorbed since the last reset into the
    /// first [`output_len`](Self::output_len) bytes of `out`, returns that
    /// length and resets the hasher. The rest of `out` keeps its value.
    ///
    /// # Panics
    ///
    /// When `out` is shorter than [`output_len`](Self::output_len).
    fn finalize_reset(&mut self, out: &mut [u8]) -> usize;

    /// Discards everything absorbed and returns to the initial state. The
    /// hasher keeps its execution path.
    fn reset(&mut self);
}
