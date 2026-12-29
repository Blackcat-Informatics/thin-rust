// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Quoted-printable body encoding of RFC 2045 section 6.7 in caller buffers.
//!
//! [`encoded_len`] and [`encode_to_slice`] write the encoded body of a byte
//! slice. CRLF in the input is a hard line break; every other byte outside
//! printable ASCII, and every `=`, is written as `=XX` with uppercase hex.
//! Lines of the output have at most 76 characters, counting the `=` of a soft
//! line break. Space and tab are written as themselves unless they end a line,
//! in which case they are written as `=20` or `=09`.
//!
//! [`decoded_len`] and [`decode_to_slice`] read the encoded body back. A
//! soft line break `=CRLF` is removed. Space and tab before a hard CRLF are
//! transport padding and are removed. Lowercase hex, a bare CR or LF, and any
//! other byte outside printable ASCII are refused with the byte offset.
//!
//! The functions take and return slices and allocate nothing. A caller that
//! has no buffer size to hand asks [`encoded_len`] or [`decoded_len`] first.

#![forbid(unsafe_code)]
#![no_std]

use core::fmt::{self, Display, Formatter};

/// Longest line of an encoded body, including the `=` of a soft break.
pub const MAX_LINE: usize = 76;

/// Why an encoding or a decoding was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum QuotedPrintableError {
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

const HEX: &[u8; 16] = b"0123456789ABCDEF";

/// One unit of the encoded body: the bytes it writes and their count.
enum Unit {
    Literal(u8),
    Escape(u8),
    HardBreak,
}

fn unit_for(byte: u8, next: Option<u8>) -> Unit {
    match byte {
        b'\r' if next == Some(b'\n') => Unit::HardBreak,
        b' ' | b'\t' if next.is_none() || next == Some(b'\r') || next == Some(b'\n') => {
            Unit::Escape(byte)
        }
        33..=60 | 62..=126 | b' ' | b'\t' => Unit::Literal(byte),
        _ => Unit::Escape(byte),
    }
}

/// Writes the encoded body into `output` when it is given and counts its
/// length either way.
fn encode(input: &[u8], mut output: Option<&mut [u8]>) -> Result<usize, QuotedPrintableError> {
    let mut written = 0;
    let mut column = 0;
    let mut index = 0;
    let mut put = |bytes: &[u8], written: &mut usize| -> Result<(), QuotedPrintableError> {
        if let Some(out) = output.as_deref_mut() {
            let end = *written + bytes.len();
            if end > out.len() {
                return Err(QuotedPrintableError::OutputTooShort {
                    needed: end,
                    available: out.len(),
                });
            }
            out[*written..end].copy_from_slice(bytes);
        }
        *written += bytes.len();
        Ok(())
    };
    while index < input.len() {
        let next = input.get(index + 1).copied();
        let unit = unit_for(input[index], next);
        match unit {
            Unit::HardBreak => {
                put(b"\r\n", &mut written)?;
                column = 0;
                index += 2;
            }
            Unit::Literal(byte) => {
                if column + 1 > MAX_LINE - 1 {
                    put(b"=\r\n", &mut written)?;
                    column = 0;
                }
                put(&[byte], &mut written)?;
                column += 1;
                index += 1;
            }
            Unit::Escape(byte) => {
                if column + 3 > MAX_LINE - 1 {
                    put(b"=\r\n", &mut written)?;
                    column = 0;
                }
                put(
                    &[b'=', HEX[(byte >> 4) as usize], HEX[(byte & 0x0f) as usize]],
                    &mut written,
                )?;
                column += 3;
                index += 1;
            }
        }
    }
    Ok(written)
}

/// Returns the length of the encoded body of `input`.
///
/// The length is exact: [`encode_to_slice`] writes this many bytes.
#[must_use]
pub fn encoded_len(input: &[u8]) -> usize {
    // Counting never fails: with no output slice, `encode` cannot refuse.
    encode(input, None).unwrap_or_default()
}

/// Writes the encoded body of `input` into `output` and returns its length.
///
/// # Errors
///
/// Returns [`QuotedPrintableError::OutputTooShort`] when `output` is shorter
/// than [`encoded_len`] of `input`. Nothing is written in that case beyond
/// the bytes already placed; the caller discards `output`.
pub fn encode_to_slice(input: &[u8], output: &mut [u8]) -> Result<usize, QuotedPrintableError> {
    encode(input, Some(output))
}

/// What one `=` of the encoded text produces.
enum Escape {
    /// An escape that writes one decoded byte.
    Byte(u8),
    /// A soft line break, which writes nothing.
    SoftBreak,
}

/// Reads the escape whose `=` is at `index`.
fn escape(text: &[u8], index: usize) -> Result<Escape, QuotedPrintableError> {
    let Some(&first) = text.get(index + 1) else {
        return Err(QuotedPrintableError::TruncatedEscape { offset: index });
    };
    if first == b'\r' {
        return match text.get(index + 2) {
            Some(b'\n') => Ok(Escape::SoftBreak),
            Some(_) => Err(QuotedPrintableError::InvalidLineEnding { offset: index + 1 }),
            None => Err(QuotedPrintableError::TruncatedEscape { offset: index }),
        };
    }
    let Some(&second) = text.get(index + 2) else {
        return Err(QuotedPrintableError::TruncatedEscape { offset: index });
    };
    let (Some(high), Some(low)) = (upper_hex(first), upper_hex(second)) else {
        return Err(QuotedPrintableError::InvalidEscape { offset: index });
    };
    Ok(Escape::Byte((high << 4) | low))
}

/// Returns the offset just past the run of spaces and tabs that starts at `index`.
fn blank_run_end(text: &[u8], index: usize) -> usize {
    let mut end = index;
    while end < text.len() && (text[end] == b' ' || text[end] == b'\t') {
        end += 1;
    }
    end
}

/// Walks the encoded text and writes its decoded bytes when a buffer is given.
fn decode(text: &[u8], mut output: Option<&mut [u8]>) -> Result<usize, QuotedPrintableError> {
    let mut written = 0;
    let mut put = |byte: u8| -> Result<(), QuotedPrintableError> {
        if let Some(out) = output.as_deref_mut() {
            if written >= out.len() {
                return Err(QuotedPrintableError::OutputTooShort {
                    needed: written + 1,
                    available: out.len(),
                });
            }
            out[written] = byte;
        }
        written += 1;
        Ok(())
    };
    let mut index = 0;
    while index < text.len() {
        let byte = text[index];
        match byte {
            b'=' => match escape(text, index)? {
                Escape::Byte(value) => {
                    put(value)?;
                    index += 3;
                }
                Escape::SoftBreak => index += 3,
            },
            b'\r' => {
                if text.get(index + 1) != Some(&b'\n') {
                    return Err(QuotedPrintableError::InvalidLineEnding { offset: index });
                }
                put(b'\r')?;
                put(b'\n')?;
                index += 2;
            }
            b'\n' => return Err(QuotedPrintableError::InvalidLineEnding { offset: index }),
            b' ' | b'\t' => {
                // Transport padding before a hard break is removed.
                let end = blank_run_end(text, index);
                let before_hard_break =
                    text.get(end) == Some(&b'\r') && text.get(end + 1) == Some(&b'\n');
                if !before_hard_break {
                    for &space in &text[index..end] {
                        put(space)?;
                    }
                }
                index = end;
            }
            33..=60 | 62..=126 => {
                put(byte)?;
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
    Ok(written)
}

/// Accepts only the uppercase hex digits RFC 2045 specifies.
fn upper_hex(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// Returns the length of the decoded bytes of `text`.
///
/// # Errors
///
/// Returns the first refusal that [`decode_to_slice`] would return.
pub fn decoded_len(text: &[u8]) -> Result<usize, QuotedPrintableError> {
    decode(text, None)
}

/// Writes the decoded bytes of `text` into `output` and returns their length.
///
/// # Errors
///
/// Returns the refusal with the offset of the byte that causes it. Returns
/// [`QuotedPrintableError::OutputTooShort`] when `output` is shorter than
/// [`decoded_len`] of `text`.
pub fn decode_to_slice(text: &[u8], output: &mut [u8]) -> Result<usize, QuotedPrintableError> {
    decode(text, Some(output))
}
