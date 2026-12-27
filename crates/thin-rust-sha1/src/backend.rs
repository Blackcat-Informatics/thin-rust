// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The named execution paths.

use crate::kernel::{self, Blocks};
use crate::portable;

/// An execution path of SHA-1.
///
/// Every path computes the same digests. A caller names one to compare it with
/// another, to time it, or to force it whatever the processor offers. Nothing
/// else, such as an environment variable, changes the selection.
///
/// The enum names every path of every target, so that a caller's code compiles
/// everywhere. A path that another processor needs is not
/// [available](Self::is_available). A later version may name a further path,
/// so a `match` outside this crate needs a wildcard arm. No method allocates
/// or panics.
///
/// ```
/// use thin_rust_sha1::{Sha1, Sha1Backend};
///
/// for path in Sha1Backend::all_available() {
///     let digest = Sha1::digest_with_backend(path, b"abc");
///     assert_eq!(digest, Some(Sha1::digest(b"abc")), "{}", path.name());
/// }
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Sha1Backend {
    /// The x86 SHA extensions, x86-64 with `sha`, `sse4.1` and `ssse3`.
    X86Sha,
    /// The Armv8 SHA1 instructions, little-endian 64-bit Arm with `sha2`.
    Aarch64Sha1,
    /// Rounds on the general registers; always available.
    Portable,
}

impl Sha1Backend {
    /// Every path, available or not. The portable path, which every build and
    /// processor can run, comes last.
    pub const ALL: &'static [Self] = &[Self::X86Sha, Self::Aarch64Sha1, Self::Portable];

    /// The path the crate runs on this build and processor: the processor's
    /// SHA-1 instructions where it has them, the portable path otherwise.
    #[must_use]
    pub fn selected() -> Self {
        Self::resolve().0
    }

    /// Pick the path and keep its checked entry point together.
    #[inline]
    pub(crate) fn resolve() -> (Self, Blocks) {
        for &path in Self::ALL {
            if let Some(blocks) = kernel::blocks(path) {
                return (path, blocks);
            }
        }
        (Self::Portable, portable::compress)
    }

    /// Every path this build and processor can run, in the order of
    /// [`ALL`](Self::ALL).
    pub fn all_available() -> impl Iterator<Item = Self> {
        Self::ALL.iter().copied().filter(|path| path.is_available())
    }

    /// Whether this build and processor can run the path.
    ///
    /// With the `std` feature the processor is asked, and the standard library
    /// keeps its answer. Without it the answer is whether the build target
    /// enables the features the path needs.
    #[must_use]
    pub fn is_available(self) -> bool {
        kernel::blocks(self).is_some()
    }

    /// The path's stable name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::X86Sha => "x86-sha",
            Self::Aarch64Sha1 => "aarch64-sha1",
            Self::Portable => "portable",
        }
    }
}
