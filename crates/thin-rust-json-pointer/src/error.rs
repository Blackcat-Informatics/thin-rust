// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The refusals of a pointer read or a slice write.

use core::fmt::{self, Display, Formatter};

use thin_rust_error::StructuredError;

/// Why a pointer was refused or a slice write did not fit.
///
/// Structured inspection reports the codes `json-pointer-missing-slash`
/// (`offset`), `json-pointer-invalid-escape` (`offset`, `byte`),
/// `json-pointer-output-too-short` (`needed`, `available`, `offset`) and
/// `json-pointer-length-overflow` (`offset`). Making, copying and inspecting a
/// refusal allocate nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum PointerError {
    /// A nonempty pointer does not begin with `/`.
    MissingSlash {
        /// The byte offset of the first byte, which must be `/`.
        offset: usize,
    },
    /// A `~` is not followed by `0` or `1`, or ends the pointer.
    InvalidEscape {
        /// The byte offset of the `~`.
        offset: usize,
        /// The byte after the `~`, or 0 when the pointer ends there.
        byte: u8,
    },
    /// An output slice cannot hold the result.
    OutputTooShort {
        /// The number of bytes the result needs.
        needed: usize,
        /// The number of bytes the slice has.
        available: usize,
    },
    /// A length does not fit in `usize`.
    LengthOverflow,
}

impl PointerError {
    /// The byte offset at which the operation cannot go on: in the pointer,
    /// or for [`OutputTooShort`](Self::OutputTooShort) the first byte the
    /// output lacks. A length overflow reports `usize::MAX`.
    #[must_use]
    pub const fn offset(&self) -> usize {
        match *self {
            Self::MissingSlash { offset } | Self::InvalidEscape { offset, .. } => offset,
            Self::OutputTooShort { available, .. } => available,
            Self::LengthOverflow => usize::MAX,
        }
    }
}

impl Display for PointerError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match *self {
            Self::MissingSlash { offset } => {
                write!(f, "a JSON pointer must begin with `/`, not byte {offset}")
            }
            Self::InvalidEscape { offset, byte: 0 } => {
                write!(f, "the `~` at byte {offset} ends the JSON pointer")
            }
            Self::InvalidEscape { offset, byte } => write!(
                f,
                "the `~` at byte {offset} is followed by byte {byte:#04x}, not 0 or 1"
            ),
            Self::OutputTooShort { needed, available } => {
                write!(f, "a result of {needed} bytes does not fit in {available}")
            }
            Self::LengthOverflow => f.write_str("JSON pointer length exceeds usize"),
        }
    }
}

impl core::error::Error for PointerError {}

impl StructuredError for PointerError {
    thin_rust_error::error_visit! {
        MissingSlash { offset } => "json-pointer-missing-slash" {
            "offset" => ByteCount(*offset as u128),
        },
        InvalidEscape { offset, byte } => "json-pointer-invalid-escape" {
            "offset" => ByteCount(*offset as u128),
            "byte" => Unsigned(u128::from(*byte)),
        },
        OutputTooShort { needed, available } => "json-pointer-output-too-short" {
            "needed" => ByteCount(*needed as u128),
            "available" => ByteCount(*available as u128),
            "offset" => ByteCount(*available as u128),
        },
        LengthOverflow => "json-pointer-length-overflow" {
            "offset" => ByteCount(usize::MAX as u128),
        },
    }
}
