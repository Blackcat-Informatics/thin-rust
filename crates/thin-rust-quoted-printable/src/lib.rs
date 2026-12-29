// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Quoted-printable body encoding of RFC 2045 section 6.7 in caller buffers.
//!
//! [`encoded_len`] and [`encode_to_slice`] write the encoded body of a byte
//! slice. The caller says with [`Content`] whether a CRLF in the input is a line
//! break of text or two bytes of other data. Printable ASCII other than
//! `=`, and space and tab inside a line, are written as themselves. Every other
//! byte is written as `=XX` with uppercase hex, including a space or tab at
//! the end of a line. Lines of the output have at most 76 characters, counting
//! the `=` of a soft line break.
//!
//! [`decoded_len`] and [`decode_to_slice`] read the encoded body back. Spaces
//! and tabs at the end of a line are transport padding and are removed, also
//! at the end of the text and after the `=` of a soft line break. A soft line
//! break is removed. Lowercase hex, a bare CR or LF, and any other byte outside
//! printable ASCII are refused with the byte offset. Lines longer than
//! [`MAX_LINE`] are read.
//!
//! The functions take and return slices and allocate nothing. A refusal writes
//! nothing.

#![forbid(unsafe_code)]
#![no_std]

use core::fmt::{self, Display, Formatter};

use thin_rust_error::StructuredError;

/// Longest line of an encoded body, including the `=` of a soft break.
pub const MAX_LINE: usize = 76;

/// Why an encoding or a decoding was refused.
///
/// Structured inspection reports the codes `quoted-printable-length-overflow`,
/// `quoted-printable-output-too-short` (`needed`, `available`),
/// `quoted-printable-invalid-byte` (`offset`, `byte`),
/// `quoted-printable-invalid-escape`, `quoted-printable-truncated-escape` and
/// `quoted-printable-invalid-line-ending` (each with `offset`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum QuotedPrintableError {
    /// The length of the encoded body does not fit in `usize`.
    LengthOverflow,
    /// The output slice is shorter than the result.
    OutputTooShort {
        /// The length the result needs.
        needed: usize,
        /// The length of the slice the caller supplied.
        available: usize,
    },
    /// A byte is not allowed in an encoded body at this offset.
    InvalidByte {
        /// The byte offset in the encoded text.
        offset: usize,
        /// The byte itself.
        byte: u8,
    },
    /// An `=` is neither a soft break nor a pair of uppercase hex digits.
    InvalidEscape {
        /// The byte offset of the `=`.
        offset: usize,
    },
    /// An `=` is followed by too few bytes to finish an escape or a break.
    TruncatedEscape {
        /// The byte offset of the `=`.
        offset: usize,
    },
    /// A CR is not followed by LF, or an LF is not preceded by CR.
    InvalidLineEnding {
        /// The byte offset of the CR or the LF.
        offset: usize,
    },
}

impl Display for QuotedPrintableError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match *self {
            Self::LengthOverflow => f.write_str("quoted-printable length exceeds usize"),
            Self::OutputTooShort { needed, available } => {
                write!(
                    f,
                    "output of {available} bytes is shorter than the {needed} needed"
                )
            }
            Self::InvalidByte { offset, byte } => {
                write!(
                    f,
                    "byte {byte:#04x} at offset {offset} is not allowed in an encoded body"
                )
            }
            Self::InvalidEscape { offset } => {
                write!(
                    f,
                    "escape at offset {offset} is neither a soft break nor two uppercase hex digits"
                )
            }
            Self::TruncatedEscape { offset } => {
                write!(f, "escape at offset {offset} ends before it is complete")
            }
            Self::InvalidLineEnding { offset } => {
                write!(f, "line ending at offset {offset} is not CRLF")
            }
        }
    }
}

impl core::error::Error for QuotedPrintableError {}

impl StructuredError for QuotedPrintableError {
    thin_rust_error::error_visit! {
        LengthOverflow => "quoted-printable-length-overflow" {},
        OutputTooShort { needed, available } => "quoted-printable-output-too-short" {
            "needed" => ByteCount(*needed as u128),
            "available" => ByteCount(*available as u128),
        },
        InvalidByte { offset, byte } => "quoted-printable-invalid-byte" {
            "offset" => ByteCount(*offset as u128),
            "byte" => Unsigned(u128::from(*byte)),
        },
        InvalidEscape { offset } => "quoted-printable-invalid-escape" {
            "offset" => ByteCount(*offset as u128),
        },
        TruncatedEscape { offset } => "quoted-printable-truncated-escape" {
            "offset" => ByteCount(*offset as u128),
        },
        InvalidLineEnding { offset } => "quoted-printable-invalid-line-ending" {
            "offset" => ByteCount(*offset as u128),
        },
    }
}

const HEX: &[u8; 16] = b"0123456789ABCDEF";

/// What the bytes of a body are, which decides what a CRLF in them means.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Content {
    /// Text in canonical form. Each CRLF is a line break and stays one. The
    /// caller converts other line endings to CRLF first; a CR or LF alone is
    /// escaped as a byte.
    Text,
    /// Any other data. It has no line breaks, so each CR and LF is escaped.
    Binary,
}

/// Hands each piece of the encoded body to `put`, in order.
fn encode(input: &[u8], content: Content, mut put: impl FnMut(&[u8])) {
    let hard_break = |at: usize| content == Content::Text && input[at..].starts_with(b"\r\n");
    let mut column = 0;
    let mut index = 0;
    while let Some(&byte) = input.get(index) {
        if hard_break(index) {
            put(b"\r\n");
            column = 0;
            index += 2;
            continue;
        }
        let escaped = [
            b'=',
            HEX[usize::from(byte >> 4)],
            HEX[usize::from(byte & 15)],
        ];
        let literal = match byte {
            b' ' | b'\t' => index + 1 < input.len() && !hard_break(index + 1),
            _ => matches!(byte, 33..=60 | 62..=126),
        };
        let unit = if literal {
            core::slice::from_ref(&byte)
        } else {
            &escaped
        };
        // The last column stays free for the `=` of a soft break.
        if column + unit.len() >= MAX_LINE {
            put(b"=\r\n");
            column = 0;
        }
        put(unit);
        column += unit.len();
        index += 1;
    }
}

/// Returns the exact length of the encoded body of `input`, or `None` when it
/// does not fit in `usize`.
#[must_use]
pub fn encoded_len(input: &[u8], content: Content) -> Option<usize> {
    let mut len = Some(0_usize);
    encode(input, content, |piece| {
        len = len.and_then(|len| len.checked_add(piece.len()));
    });
    len
}

/// Writes the encoded body of `input` to the front of `output` and returns its
/// length.
///
/// # Errors
///
/// Returns [`QuotedPrintableError::OutputTooShort`] when `output` is shorter
/// than [`encoded_len`] of `input`, and
/// [`QuotedPrintableError::LengthOverflow`] when that length does not fit in
/// `usize`. Nothing is written in either case.
pub fn encode_to_slice(
    input: &[u8],
    content: Content,
    output: &mut [u8],
) -> Result<usize, QuotedPrintableError> {
    let needed = encoded_len(input, content).ok_or(QuotedPrintableError::LengthOverflow)?;
    check_room(needed, output)?;
    let mut written = 0;
    encode(input, content, |piece| {
        output[written..written + piece.len()].copy_from_slice(piece);
        written += piece.len();
    });
    Ok(written)
}

fn check_room(needed: usize, output: &[u8]) -> Result<(), QuotedPrintableError> {
    let available = output.len();
    if needed > available {
        return Err(QuotedPrintableError::OutputTooShort { needed, available });
    }
    Ok(())
}

/// What one `=` of the encoded text stands for.
enum Escape {
    /// Two hex digits that give one byte.
    Byte(u8),
    /// A soft line break, with the offset just past it.
    SoftBreak(usize),
}

/// Reads the escape whose `=` is at `index`.
fn escape(text: &[u8], index: usize) -> Result<Escape, QuotedPrintableError> {
    let truncated = QuotedPrintableError::TruncatedEscape { offset: index };
    // Padding that transport added after the `=` of a soft break is removed.
    let end = blank_run_end(text, index + 1);
    match (text.get(end), text.get(end + 1)) {
        (None, _) | (Some(b'\r'), None) => return Err(truncated),
        (Some(b'\r'), Some(b'\n')) => return Ok(Escape::SoftBreak(end + 2)),
        _ => {}
    }
    let digit = |at: usize| {
        let &byte = text.get(at).ok_or(truncated)?;
        upper_hex(byte).ok_or(QuotedPrintableError::InvalidEscape { offset: index })
    };
    Ok(Escape::Byte((digit(index + 1)? << 4) | digit(index + 2)?))
}

/// Returns the offset just past the run of spaces and tabs that starts at `index`.
fn blank_run_end(text: &[u8], index: usize) -> usize {
    text[index..]
        .iter()
        .position(|byte| !matches!(byte, b' ' | b'\t'))
        .map_or(text.len(), |run| index + run)
}

/// Checks the encoded text and hands each decoded piece to `put`, in order.
fn decode(text: &[u8], mut put: impl FnMut(&[u8])) -> Result<(), QuotedPrintableError> {
    let mut index = 0;
    while let Some(&byte) = text.get(index) {
        match byte {
            b'=' => match escape(text, index)? {
                Escape::Byte(value) => {
                    put(&[value]);
                    index += 3;
                }
                Escape::SoftBreak(end) => index = end,
            },
            b'\r' if text.get(index + 1) == Some(&b'\n') => {
                put(b"\r\n");
                index += 2;
            }
            b'\r' | b'\n' => {
                return Err(QuotedPrintableError::InvalidLineEnding { offset: index });
            }
            b' ' | b'\t' => {
                let end = blank_run_end(text, index);
                // Padding at the end of a line was added by transport.
                if !matches!(text.get(end), None | Some(b'\r')) {
                    put(&text[index..end]);
                }
                index = end;
            }
            33..=126 => {
                put(&[byte]);
                index += 1;
            }
            _ => {
                return Err(QuotedPrintableError::InvalidByte {
                    offset: index,
                    byte,
                });
            }
        }
    }
    Ok(())
}

/// Accepts only the uppercase hex digits RFC 2045 specifies.
fn upper_hex(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// Returns the exact length of the decoded bytes of `text`, after checking all
/// of it.
///
/// # Errors
///
/// Returns the first refusal of the text, with its byte offset.
pub fn decoded_len(text: &[u8]) -> Result<usize, QuotedPrintableError> {
    // The decoded bytes are never longer than the text, so this cannot overflow.
    let mut len = 0;
    decode(text, |piece| len += piece.len())?;
    Ok(len)
}

/// Writes the decoded bytes of `text` to the front of `output` and returns
/// their length.
///
/// # Errors
///
/// Returns the first refusal of the text, with its byte offset, and otherwise
/// [`QuotedPrintableError::OutputTooShort`] when `output` is shorter than
/// [`decoded_len`] of `text`. Nothing is written in either case.
pub fn decode_to_slice(text: &[u8], output: &mut [u8]) -> Result<usize, QuotedPrintableError> {
    check_room(decoded_len(text)?, output)?;
    let mut written = 0;
    decode(text, |piece| {
        output[written..written + piece.len()].copy_from_slice(piece);
        written += piece.len();
    })?;
    Ok(written)
}
