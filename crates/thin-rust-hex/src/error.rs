// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The refusals of a read or a slice write.

use core::fmt::{self, Display, Formatter};

use thin_rust_error::StructuredError;

/// Why a base16 read or a slice write was refused.
///
/// Structured inspection reports the codes `hex-odd-length` (`len`,
/// `offset`), `hex-invalid-digit` (`offset`, `byte`) and
/// `hex-output-too-short` (`needed`, `available`, `offset`). Every field is a
/// byte count except `byte`, an unsigned integer. Making, copying and
/// inspecting a refusal allocate nothing. A stream too long for the
/// target reports `hex-length-overflow` with `offset` of `usize::MAX`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum HexError {
    /// Adding a chunk would put its end beyond the representable offsets.
    LengthOverflow,
    /// The text holds an odd number of digits, so its last byte is half a
    /// pair.
    OddLength {
        /// The number of bytes in the text.
        len: usize,
    },
    /// A byte of the text is not a digit of the lexical space being read.
    InvalidDigit {
        /// The byte offset of the first such byte.
        offset: usize,
        /// The byte itself.
        byte: u8,
    },
    /// An output slice cannot hold the result.
    OutputTooShort {
        /// The number of bytes the result needs.
        needed: usize,
        /// The number of bytes the slice has.
        available: usize,
    },
}

impl HexError {
    /// The byte offset at which the operation cannot go on.
    ///
    /// In the text, the last byte of an odd length, which has no partner, or
    /// the first byte that is not a digit. In the output, the first byte that
    /// the slice lacks. A cumulative length overflow reports `usize::MAX`.
    ///
    /// ```
    /// use thin_rust_hex::{decode_to_slice, encode_to_slice};
    ///
    /// let offset = |text| decode_to_slice(text, &mut [0; 4]).map_err(|error| error.offset());
    /// assert_eq!(offset("abc"), Err(2));
    /// assert_eq!(offset("0g"), Err(1));
    /// let mut short = [0; 1];
    /// let refused = encode_to_slice(&[0xab], &mut short);
    /// assert_eq!(refused.map_err(|error| error.offset()), Err(1));
    /// ```
    #[must_use]
    pub const fn offset(&self) -> usize {
        match *self {
            Self::LengthOverflow => usize::MAX,
            Self::OddLength { len } => len.saturating_sub(1),
            Self::InvalidDigit { offset, .. } => offset,
            Self::OutputTooShort { available, .. } => available,
        }
    }
}

impl Display for HexError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match *self {
            Self::LengthOverflow => f.write_str("hex input length exceeds usize"),
            Self::OddLength { len } => {
                write!(f, "hex text of {len} bytes has an odd number of digits")
            }
            Self::InvalidDigit { offset, byte } if byte.is_ascii_graphic() => write!(
                f,
                "`{}` at byte {offset} is not a hex digit",
                char::from(byte)
            ),
            Self::InvalidDigit { offset, byte } => {
                write!(f, "byte {byte:#04x} at offset {offset} is not a hex digit")
            }
            Self::OutputTooShort { needed, available } => {
                write!(f, "a result of {needed} bytes does not fit in {available}")
            }
        }
    }
}

impl core::error::Error for HexError {}

impl StructuredError for HexError {
    thin_rust_error::error_visit! {
        LengthOverflow => "hex-length-overflow" {
            "offset" => ByteCount(usize::MAX as u128),
        },
        OddLength { len } => "hex-odd-length" {
            "len" => ByteCount(*len as u128),
            "offset" => ByteCount(len.saturating_sub(1) as u128),
        },
        InvalidDigit { offset, byte } => "hex-invalid-digit" {
            "offset" => ByteCount(*offset as u128),
            "byte" => Unsigned(u128::from(*byte)),
        },
        OutputTooShort { needed, available } => "hex-output-too-short" {
            "needed" => ByteCount(*needed as u128),
            "available" => ByteCount(*available as u128),
            "offset" => ByteCount(*available as u128),
        },
    }
}
