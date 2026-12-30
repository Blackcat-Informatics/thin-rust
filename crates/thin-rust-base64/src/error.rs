// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The refusals of a read or a slice write.

use core::fmt::{self, Display, Formatter};

use thin_rust_error::StructuredError;

/// Why a base64 read or a slice write was refused.
///
/// Structured inspection reports the codes `base64-length-overflow` (`offset`
/// of `usize::MAX`),
/// `base64-invalid-byte` (`offset`, `byte`), `base64-misplaced-padding`,
/// `base64-nonzero-unused-bits`, `base64-trailing-data`,
/// `base64-incomplete-group` (each with `offset`) and
/// `base64-output-too-short` (`needed`, `available`, `offset`). Making,
/// copying and inspecting a refusal allocate nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Base64Error {
    /// A length or a stream offset does not fit in `usize`.
    LengthOverflow,
    /// A byte that is neither in the alphabet of the form, nor admitted white
    /// space, nor `=` in the padded form.
    InvalidByte {
        /// The byte offset in the text.
        offset: usize,
        /// The byte itself.
        byte: u8,
    },
    /// An `=` before the third character of a group, or a character of the
    /// alphabet between the two `=` of a group.
    MisplacedPadding {
        /// The byte offset in the text.
        offset: usize,
    },
    /// The last character of a short group holds bits that no byte takes.
    NonzeroUnusedBits {
        /// The byte offset of that character.
        offset: usize,
    },
    /// A character of the alphabet or an `=` after a padded group.
    TrailingData {
        /// The byte offset in the text.
        offset: usize,
    },
    /// The padded form ends inside a group of four, or the unpadded form ends
    /// in a group of one character.
    IncompleteGroup {
        /// The length of the text.
        offset: usize,
    },
    /// An output slice cannot hold the result.
    OutputTooShort {
        /// The number of bytes the result needs.
        needed: usize,
        /// The number of bytes the slice has.
        available: usize,
    },
}

impl Base64Error {
    /// The byte offset at which the operation cannot go on: in the text, or
    /// for [`OutputTooShort`](Self::OutputTooShort) the first byte that the
    /// output lacks. A length overflow reports `usize::MAX`.
    #[must_use]
    pub const fn offset(&self) -> usize {
        match *self {
            Self::LengthOverflow => usize::MAX,
            Self::InvalidByte { offset, .. }
            | Self::MisplacedPadding { offset }
            | Self::NonzeroUnusedBits { offset }
            | Self::TrailingData { offset }
            | Self::IncompleteGroup { offset } => offset,
            Self::OutputTooShort { available, .. } => available,
        }
    }
}

impl Display for Base64Error {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match *self {
            Self::LengthOverflow => f.write_str("base64 length exceeds usize"),
            Self::InvalidByte { offset, byte } => {
                write!(f, "byte {byte:#04x} at offset {offset} is not base64")
            }
            Self::MisplacedPadding { offset } => {
                write!(f, "base64 padding is misplaced at byte {offset}")
            }
            Self::NonzeroUnusedBits { offset } => {
                write!(
                    f,
                    "the base64 character at byte {offset} has unused bits set"
                )
            }
            Self::TrailingData { offset } => {
                write!(f, "base64 text goes on after its padding at byte {offset}")
            }
            Self::IncompleteGroup { offset } => {
                write!(f, "base64 text ends inside a group at byte {offset}")
            }
            Self::OutputTooShort { needed, available } => {
                write!(f, "a result of {needed} bytes does not fit in {available}")
            }
        }
    }
}

impl core::error::Error for Base64Error {}

impl StructuredError for Base64Error {
    thin_rust_error::error_visit! {
        LengthOverflow => "base64-length-overflow" {
            "offset" => ByteCount(usize::MAX as u128),
        },
        InvalidByte { offset, byte } => "base64-invalid-byte" {
            "offset" => ByteCount(*offset as u128),
            "byte" => Unsigned(u128::from(*byte)),
        },
        MisplacedPadding { offset } => "base64-misplaced-padding" {
            "offset" => ByteCount(*offset as u128),
        },
        NonzeroUnusedBits { offset } => "base64-nonzero-unused-bits" {
            "offset" => ByteCount(*offset as u128),
        },
        TrailingData { offset } => "base64-trailing-data" {
            "offset" => ByteCount(*offset as u128),
        },
        IncompleteGroup { offset } => "base64-incomplete-group" {
            "offset" => ByteCount(*offset as u128),
        },
        OutputTooShort { needed, available } => "base64-output-too-short" {
            "needed" => ByteCount(*needed as u128),
            "available" => ByteCount(*available as u128),
            "offset" => ByteCount(*available as u128),
        },
    }
}
