// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The named execution paths.

use crate::kernel::{self, Crc32Update};
use crate::{Crc32, portable};

/// An execution path of [`Crc32`].
///
/// Every path computes the same value. A caller names one to compare it with
/// another, to time it, or to force it whatever the processor offers. Nothing
/// else, such as an environment variable, changes the selection.
///
/// The enum names every path of every target, so that a caller's code compiles
/// everywhere. A path another processor needs is not
/// [available](Self::is_available). A later version may name a further path,
/// so a `match` outside this crate needs a wildcard arm. No method allocates
/// or panics.
///
/// ```
/// use thin_rust_crc32::Crc32Backend;
///
/// for path in Crc32Backend::all_available() {
///     assert_eq!(path.checksum(b"123456789"), Some(0xCBF4_3926), "{}", path.name());
/// }
/// assert!(Crc32Backend::selected().is_available());
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Crc32Backend {
    /// Folding of 256 bytes at a time with `vpclmulqdq` on 512-bit vectors,
    /// x86-64 with `avx512f`, `vpclmulqdq`, `pclmulqdq` and `sse4.1`. An input
    /// below 256 bytes folds 64 at a time, and one below 128 takes the steps of
    /// [`X86Pclmulqdq`](Self::X86Pclmulqdq).
    X86Avx512Vpclmulqdq,
    /// Folding of 64 bytes at a time with `pclmulqdq` and a Barrett reduction,
    /// x86-64 with `pclmulqdq` and `sse4.1`. An input below 16 bytes takes the
    /// tables.
    X86Pclmulqdq,
    /// The Armv8 `crc32` instructions, eight bytes in each, little-endian 64-bit
    /// Arm with `crc`.
    Aarch64Crc32,
    /// `pmull` folding of 64 bytes at a time, finished by the `crc32`
    /// instructions, little-endian 64-bit Arm with `aes` and `crc`. Such a
    /// processor also has [`Aarch64Crc32`](Self::Aarch64Crc32), which comes
    /// first, so this path runs only by name.
    Aarch64Pmull,
    /// Sixteen lookup tables; always available.
    Portable,
}

impl Crc32Backend {
    /// Every path, available or not. The portable path, which every build and
    /// processor can run, comes last.
    pub const ALL: &'static [Self] = &[
        Self::X86Avx512Vpclmulqdq,
        Self::X86Pclmulqdq,
        Self::Aarch64Crc32,
        Self::Aarch64Pmull,
        Self::Portable,
    ];

    /// The path [`Crc32::new`] and [`Crc32::checksum`] run on this build and
    /// processor: the first available one of [`ALL`](Self::ALL).
    #[must_use]
    pub fn selected() -> Self {
        Self::selected_update().0
    }

    /// The selected path and its function.
    #[inline]
    pub(crate) fn selected_update() -> (Self, Crc32Update) {
        for &path in Self::ALL {
            if let Some(update) = kernel::updater(path) {
                return (path, update);
            }
        }
        (Self::Portable, portable::update)
    }

    /// Whether this build and processor can run the path.
    ///
    /// With the `std` feature the processor is asked, and the standard library
    /// keeps its answer. Without it the answer is whether the build target
    /// enables the features the path needs.
    #[must_use]
    pub fn is_available(self) -> bool {
        kernel::updater(self).is_some()
    }

    /// Every path this build and processor can run, in the order of
    /// [`ALL`](Self::ALL).
    pub fn all_available() -> impl Iterator<Item = Self> {
        Self::ALL.iter().copied().filter(|path| path.is_available())
    }

    /// The path's stable name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::X86Avx512Vpclmulqdq => "x86-avx512-vpclmulqdq",
            Self::X86Pclmulqdq => "x86-pclmulqdq",
            Self::Aarch64Crc32 => "aarch64-crc32",
            Self::Aarch64Pmull => "aarch64-pmull",
            Self::Portable => "portable",
        }
    }

    /// A CRC over no bytes yet that stays on this path. `None` when the
    /// processor cannot run it.
    #[must_use]
    pub fn hasher(self) -> Option<Crc32> {
        kernel::updater(self).map(|update| Crc32::on(self, update))
    }

    /// The CRC-32 of `data` on this path. `None` when the processor cannot run
    /// it.
    #[must_use]
    pub fn checksum(self, data: &[u8]) -> Option<u32> {
        self.hasher().map(|mut crc| {
            crc.update(data);
            crc.finalize()
        })
    }
}
