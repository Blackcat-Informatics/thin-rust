// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The named execution paths of the encoder.

use crate::kernel;

/// A base16 encoding path. An input longer than [`SHORT_MAX`](crate::SHORT_MAX)
/// bytes renders through [`selected`](Self::selected).
///
/// Every path computes the same bytes. A caller names one to compare it with
/// another, to time it, or to force it whatever the processor offers.
/// Nothing else, such as an environment variable, changes the selection.
///
/// The enum names every path of every target, so that a caller's code
/// compiles everywhere. A path another processor needs is not
/// [available](Self::is_available). A later version may name a further path,
/// so a `match` outside this crate needs a wildcard arm. No method allocates
/// or panics.
///
/// ```
/// use thin_rust_hex::HexBackend;
///
/// let mut digits = [0; 4];
/// assert_eq!(HexBackend::Portable.encode(&[0xc3, 0xa9], &mut digits), Some(()));
/// assert_eq!(&digits, b"c3a9");
/// assert!(HexBackend::selected().is_available());
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum HexBackend {
    /// The compare-select loop, which the compiler packs on every vector
    /// target; always available.
    Portable,
    /// AVX2 `vpshufb` nibble lookup, x86-64 with `avx2`.
    X86Avx2,
    /// SSSE3 `pshufb` nibble lookup, x86-64 with `ssse3`.
    X86Ssse3,
    /// NEON `tbl` nibble lookup, little-endian 64-bit Arm with `neon`.
    Aarch64Neon,
    /// wasm `i8x16.swizzle` nibble lookup, in a build with `simd128` enabled.
    Wasm32Simd128,
}

impl HexBackend {
    /// Every path, available or not, in order of preference: the vector
    /// paths, the one with wider vectors first, then the portable path, which
    /// every build and processor can run.
    pub const ALL: &'static [Self] = &[
        Self::X86Avx2,
        Self::X86Ssse3,
        Self::Aarch64Neon,
        Self::Wasm32Simd128,
        Self::Portable,
    ];

    /// The path the crate runs for long inputs on this build and processor:
    /// the first available path of [`ALL`](Self::ALL).
    ///
    /// On x86-64 that is [`X86Avx2`](Self::X86Avx2) wherever `avx2` is
    /// available. A build target that enables `avx2` therefore never selects
    /// [`X86Ssse3`](Self::X86Ssse3), which gains nothing certain over the
    /// portable loop once the compiler packs that loop into AVX2 vectors.
    #[must_use]
    pub fn selected() -> Self {
        Self::all_available().next().unwrap_or(Self::Portable)
    }

    /// Whether this build and processor can run the path.
    ///
    /// With the `std` feature the processor is asked, and the standard
    /// library keeps its answer. Without it the answer is whether the build
    /// target enables the features the path needs.
    #[must_use]
    pub fn is_available(self) -> bool {
        kernel::encoder(self).is_some()
    }

    /// Every path this build and processor can run, in order of preference.
    pub fn all_available() -> impl Iterator<Item = Self> {
        Self::ALL
            .iter()
            .copied()
            .filter(|backend| backend.is_available())
    }

    /// The path's stable name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Portable => "portable",
            Self::X86Avx2 => "x86-avx2",
            Self::X86Ssse3 => "x86-ssse3",
            Self::Aarch64Neon => "aarch64-neon",
            Self::Wasm32Simd128 => "wasm32-simd128",
        }
    }

    /// Writes the lowercase base16 encoding of `input` into `output` on this
    /// path, whatever the length. `None`, writing nothing, when the processor
    /// cannot run the path or `output` is not exactly twice as long as
    /// `input`.
    pub fn encode(self, input: &[u8], output: &mut [u8]) -> Option<()> {
        self.encode_case(input, output, false)
    }

    /// [`encode`](Self::encode) with `A`-`F`.
    pub fn encode_upper(self, input: &[u8], output: &mut [u8]) -> Option<()> {
        self.encode_case(input, output, true)
    }

    fn encode_case(self, input: &[u8], output: &mut [u8], upper: bool) -> Option<()> {
        if Some(output.len()) != input.len().checked_mul(2) {
            return None;
        }
        kernel::encoder(self).map(|encode| encode(input, output, upper))
    }
}
