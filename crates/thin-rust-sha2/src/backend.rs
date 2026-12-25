// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The named execution paths.

use crate::batch::{Digests, LANES, Lanes, one_by_one};
use crate::kernel::{self, Sha256Blocks, Sha512Blocks};
use crate::portable::{compress32, compress64};

/// A family of paths. `selects` lists the paths that may be selected, the
/// fastest first.
macro_rules! family {
    (
        $(#[$meta:meta])*
        $family:ident {
            $($(#[$doc:meta])* $variant:ident = $name:literal,)+
        }
        selects: [$($preferred:ident),+];
        $(#[$selected:meta])*
        selected;
    ) => {
        $(#[$meta])*
        ///
        /// Every path computes the same digests. A caller names one to compare
        /// it with another, to time it, or to force it whatever the processor
        /// offers. Nothing else, such as an environment variable, changes the
        /// selection.
        ///
        /// The enum names every path of every target, so that a caller's code
        /// compiles everywhere. A path that another processor needs is not
        /// [available](Self::is_available). A later version may name a further
        /// path, so a `match` outside this crate needs a wildcard arm. No
        /// method allocates or panics.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        #[non_exhaustive]
        pub enum $family {
            $($(#[$doc])* $variant,)+
        }

        impl $family {
            /// Every path, available or not. The portable path, which every
            /// build and processor can run, comes last.
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];

            $(#[$selected])*
            #[must_use]
            pub fn selected() -> Self {
                [$(Self::$preferred),+]
                    .into_iter()
                    .find(|path| path.is_available())
                    .unwrap_or(Self::Portable)
            }

            /// Every path this build and processor can run, in the order of
            /// [`ALL`](Self::ALL).
            pub fn all_available() -> impl Iterator<Item = Self> {
                Self::ALL.iter().copied().filter(|path| path.is_available())
            }

            /// Whether this build and processor can run the path.
            ///
            /// With the `std` feature the processor is asked, and the standard
            /// library keeps its answer. Without it the answer is whether the
            /// build target enables the features the path needs.
            #[must_use]
            pub fn is_available(self) -> bool {
                self.can_run()
            }

            /// The path's stable name.
            #[must_use]
            pub const fn name(self) -> &'static str {
                match self {
                    $(Self::$variant => $name,)+
                }
            }
        }
    };
}

family!(
    /// An execution path of SHA-224 and SHA-256.
    ///
    /// ```
    /// use thin_rust_sha2::{Sha256, Sha256Backend};
    ///
    /// let portable = Sha256::digest_with_backend(Sha256Backend::Portable, b"abc");
    /// assert_eq!(portable, Some(Sha256::digest(b"abc")));
    /// assert!(Sha256Backend::selected().is_available());
    /// ```
    Sha256Backend {
        /// The x86 SHA extensions, x86-64 with `sha`, `sse4.1` and `ssse3`.
        X86Sha = "x86-sha",
        /// The Armv8 SHA2 instructions, little-endian 64-bit Arm with `sha2`.
        Aarch64Sha2 = "aarch64-sha2",
        /// Rounds on the general registers; always available.
        Portable = "portable",
    }
    selects: [X86Sha, Aarch64Sha2];
    /// The path the crate runs on this build and processor: the processor's
    /// SHA-256 instructions where it has them, the portable path otherwise.
    selected;
);

family!(
    /// An execution path of SHA-384 and SHA-512.
    ///
    /// ```
    /// use thin_rust_sha2::{Sha512, Sha512Backend};
    ///
    /// for path in Sha512Backend::all_available() {
    ///     let digest = Sha512::digest_with_backend(path, b"abc");
    ///     assert_eq!(digest, Some(Sha512::digest(b"abc")), "{}", path.name());
    /// }
    /// ```
    Sha512Backend {
        /// An AVX-512 message schedule, two words in a vector, with rounds on
        /// the general registers, x86-64 with `avx512f`, `avx512vl` and `bmi2`.
        X86Avx512Vl = "x86-avx512vl",
        /// The x86 SHA512 extension, x86-64 with `sha512` and `avx2`. No
        /// measurement of it exists, so it is never
        /// [selected](Self::selected).
        X86Sha512 = "x86-sha512",
        /// The Armv8 SHA512 instructions, little-endian 64-bit Arm with `sha3`.
        Aarch64Sha512 = "aarch64-sha512",
        /// Rounds on the general registers; always available.
        Portable = "portable",
    }
    selects: [X86Avx512Vl, Aarch64Sha512];
    /// The path the crate runs on this build and processor: the vector
    /// schedule or the Armv8 instructions where the processor has them, the
    /// portable path otherwise.
    selected;
);

family!(
    /// An execution path of [`Sha256Batch`](crate::Sha256Batch).
    Sha256BatchBackend {
        /// Sixteen messages in the lanes of AVX-512 vectors, x86-64 with
        /// `avx512f` and `avx512bw`.
        X86Avx512 = "x86-avx512",
        /// One message after the other on [`Sha256Backend::selected`]; always
        /// available.
        Serial = "serial",
        /// One message after the other on the portable path of SHA-256; always
        /// available.
        Portable = "portable",
    }
    selects: [X86Avx512, Serial];
    /// The path for a full batch of messages of one length.
    /// [`Sha256Batch::finish_reset`](crate::Sha256Batch::finish_reset) states
    /// when it takes [`Serial`](Self::Serial) instead.
    selected;
);

impl Sha256Backend {
    fn can_run(self) -> bool {
        kernel::sha256(self).is_some()
    }

    #[inline]
    pub(crate) fn selected_blocks() -> Sha256Blocks {
        kernel::sha256(Self::selected()).unwrap_or(compress32)
    }
}

impl Sha512Backend {
    fn can_run(self) -> bool {
        kernel::sha512(self).is_some()
    }

    #[inline]
    pub(crate) fn selected_blocks() -> Sha512Blocks {
        kernel::sha512(Self::selected()).unwrap_or(compress64)
    }
}

impl Sha256BatchBackend {
    fn can_run(self) -> bool {
        matches!(self, Self::Serial | Self::Portable) || kernel::sha256_batch(self).is_some()
    }

    /// The faster path for messages of these numbers of blocks.
    pub(crate) fn selected_for(blocks: &[u8; LANES]) -> Self {
        // The measured numbers of equal messages from which the lanes win.
        let lanes_that_pay = match Sha256Backend::selected() {
            Sha256Backend::Portable => 2,
            _ => 8,
        };
        let total: usize = blocks.iter().copied().map(usize::from).sum();
        let longest = blocks.iter().copied().max().map_or(0, usize::from);
        if total >= lanes_that_pay * longest {
            Self::selected()
        } else {
            Self::Serial
        }
    }

    /// The digests of the messages in the lanes, if the path is available.
    pub(crate) fn run(self, lanes: &Lanes, blocks: &[u8; LANES]) -> Option<Digests> {
        match self {
            Self::X86Avx512 => kernel::sha256_batch(self).map(|hash| hash(lanes, blocks)),
            Self::Serial => Some(one_by_one(Sha256Backend::selected_blocks(), lanes, blocks)),
            Self::Portable => Some(one_by_one(compress32, lanes, blocks)),
        }
    }
}
