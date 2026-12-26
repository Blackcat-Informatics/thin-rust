// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The named execution paths.

use crate::kernel::{self, Kernel};
use crate::tree::{HASH, Mode, hash_on};
use crate::{Hash, Streaming};

/// An execution path of the crate.
///
/// Every path computes the same bytes in every mode. A caller names one to
/// compare it with another, to time it, or to force it whatever the processor
/// offers. Nothing else, such as an environment variable, changes the
/// selection.
///
/// The enum names every path of every target, so that a caller's code compiles
/// everywhere. A path that another processor needs is not
/// [available](Self::is_available). A later version may name a further path, so
/// a `match` outside this crate needs a wildcard arm. No method allocates or
/// panics.
///
/// ```
/// use thin_rust_blake3::{Blake3Backend, hash};
///
/// for path in Blake3Backend::all_available() {
///     assert_eq!(path.hash(b"abc"), Some(hash(b"abc")), "{}", path.name());
/// }
/// assert!(Blake3Backend::selected().is_available());
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Blake3Backend {
    /// Sixteen chunks in the lanes of 512-bit vectors, x86-64 with `avx512f`
    /// and `avx2`.
    X86Avx512,
    /// Eight chunks in the lanes of 256-bit vectors, x86-64 with `avx2`.
    X86Avx2,
    /// Four chunks in the lanes of 128-bit vectors, x86-64 with `sse2`.
    X86Sse2,
    /// Four chunks in the lanes of 128-bit vectors, little-endian 64-bit Arm
    /// with `neon`.
    Aarch64Neon,
    /// Four chunks in the lanes of 128-bit vectors, WebAssembly built with
    /// `simd128`.
    Wasm32Simd128,
    /// One block after the other on the general registers; always available.
    Portable,
}

impl Blake3Backend {
    /// Every path, available or not. The portable path, which every build and
    /// processor can run, comes last.
    pub const ALL: &'static [Self] = &[
        Self::X86Avx512,
        Self::X86Avx2,
        Self::X86Sse2,
        Self::Aarch64Neon,
        Self::Wasm32Simd128,
        Self::Portable,
    ];

    /// The path that every other item runs on this build and processor: the
    /// first available one of [`ALL`](Self::ALL).
    #[must_use]
    pub fn selected() -> Self {
        Self::all_available().next().unwrap_or(Self::Portable)
    }

    #[inline]
    pub(crate) fn selected_kernel() -> &'static Kernel {
        for &path in Self::ALL {
            if let Some(kernel) = kernel::kernel(path) {
                return kernel;
            }
        }
        unreachable!("the portable path is always available")
    }

    /// Whether this build and processor can run the path.
    ///
    /// With the `std` feature the processor is asked, and the standard library
    /// keeps its answer. Without it the answer is whether the build target
    /// enables the features the path needs. For `simd128` the build decides in
    /// both.
    #[must_use]
    pub fn is_available(self) -> bool {
        kernel::kernel(self).is_some()
    }

    /// Every path this build and processor can run, in the order of
    /// [`ALL`](Self::ALL).
    pub fn all_available() -> impl Iterator<Item = Self> {
        Self::ALL
            .iter()
            .filter_map(|&path| kernel::kernel(path).map(|_| path))
    }

    /// The path's stable name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::X86Avx512 => "x86-avx512",
            Self::X86Avx2 => "x86-avx2",
            Self::X86Sse2 => "x86-sse2",
            Self::Aarch64Neon => "aarch64-neon",
            Self::Wasm32Simd128 => "wasm32-simd128",
            Self::Portable => "portable",
        }
    }

    /// [`hash`](crate::hash) on this path. `None` when this build and processor
    /// cannot run it.
    #[must_use]
    pub fn hash(self, data: &[u8]) -> Option<Hash> {
        kernel::kernel(self).map(|kernel| hash_on(kernel, data, &HASH))
    }

    /// [`Streaming::new`] on this path. `None` when this build and processor
    /// cannot run it.
    #[inline]
    #[must_use]
    pub fn streaming<const BUFFER: usize>(self) -> Option<Streaming<BUFFER>> {
        // A constant, not a clone of `HASH`, and inlined as the two below are:
        // the hasher is about 18 KiB, and otherwise it is copied on return.
        kernel::kernel(self).map(|kernel| Streaming::on(kernel, Mode::unkeyed(0)))
    }

    /// [`Streaming::new_keyed`] on this path. `None` when this build and
    /// processor cannot run it.
    #[inline]
    #[must_use]
    pub fn keyed_streaming<const BUFFER: usize>(self, key: &[u8; 32]) -> Option<Streaming<BUFFER>> {
        kernel::kernel(self).map(|kernel| Streaming::on(kernel, Mode::keyed(key)))
    }

    /// [`Streaming::new_derive_key`] on this path, which hashes the context as
    /// well. `None` when this build and processor cannot run it.
    #[inline]
    #[must_use]
    pub fn derive_key_streaming<const BUFFER: usize>(
        self,
        context: &str,
    ) -> Option<Streaming<BUFFER>> {
        kernel::kernel(self).map(|kernel| Streaming::on(kernel, Mode::derive_key(kernel, context)))
    }
}
