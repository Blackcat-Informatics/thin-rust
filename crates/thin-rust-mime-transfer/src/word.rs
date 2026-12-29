// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Encoded words of RFC 2047: `=?charset?B?text?=` and `=?charset?Q?text?=`.
//!
//! The caller chooses the header context in which a word is read, the charset
//! label and the conversion of decoded bytes. This module only checks the
//! grammar of one word, decodes its text and writes one word.

use core::fmt::{self, Display, Formatter};

use thin_rust_base64::{Base64Error, Whitespace, decode_to_slice, encode_to_slice, encoded_len};
use thin_rust_error::StructuredError;

/// Longest encoded word, including its delimiters (RFC 2047, section 2).
pub const MAX_WORD: usize = 75;

/// The encoding of an encoded word's text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Encoding {
    /// `B`: base64 of RFC 4648 with padding.
    Base64,
    /// `Q`: the quoted-printable variant of RFC 2047, section 4.2.
    QuotedPrintable,
}

/// Why an encoded word was refused. Every position is a byte offset in the
/// word itself, from its opening `=`.
///
/// Structured inspection reports the codes `encoded-word-malformed`,
/// `encoded-word-invalid-charset`, `encoded-word-invalid-encoding`,
/// `encoded-word-empty-text` and `encoded-word-invalid-escape` (each with
/// `offset` except the first), `encoded-word-too-long` (`length`),
/// `encoded-word-invalid-text` (`offset`, `byte`), `encoded-word-base64`
/// (`offset`, `cause`) and `encoded-word-output-too-short` (`needed`,
/// `available`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum WordError {
    /// The input lacks the opening `=?`, the closing `?=` or a `?` between the
    /// charset, the encoding and the text.
    NotAnEncodedWord,
    /// The charset is empty or holds a byte that RFC 2047 does not allow.
    InvalidCharset {
        /// The offset of the byte.
        offset: usize,
    },
    /// The encoding is neither `B` nor `Q`, in either letter case.
    InvalidEncoding {
        /// The offset of the encoding letter.
        offset: usize,
    },
    /// The word is longer than [`MAX_WORD`] characters.
    TooLong {
        /// The length of the word.
        length: usize,
    },
    /// The text is empty.
    EmptyText {
        /// The offset at which the text should begin.
        offset: usize,
    },
    /// The text holds a `?`, a space or a byte outside printable ASCII.
    InvalidText {
        /// The offset of the byte.
        offset: usize,
        /// The byte itself.
        byte: u8,
    },
    /// An `=` in a `Q` text is not followed by two hex digits.
    InvalidEscape {
        /// The offset of the `=`.
        offset: usize,
    },
    /// A `B` text is not valid base64; the offset is within the word.
    Base64 {
        /// The offset of the failing base64 byte within the word.
        offset: usize,
        /// The refusal of the base64 reader, with its offset relative to the text.
        cause: Base64Error,
    },
    /// The caller's buffer is shorter than the result.
    OutputTooShort {
        /// The length the result needs.
        needed: usize,
        /// The length of the buffer.
        available: usize,
    },
}

impl Display for WordError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match *self {
            Self::NotAnEncodedWord => write!(f, "not an encoded word"),
            Self::InvalidCharset { offset } => write!(f, "charset at offset {offset} is invalid"),
            Self::InvalidEncoding { offset } => {
                write!(f, "encoding at offset {offset} is neither B nor Q")
            }
            Self::TooLong { length } => {
                write!(f, "encoded word of {length} characters exceeds {MAX_WORD}")
            }
            Self::EmptyText { offset } => write!(f, "text at offset {offset} is empty"),
            Self::InvalidText { offset, byte } => {
                write!(
                    f,
                    "byte {byte:#04x} at offset {offset} is not allowed in the text"
                )
            }
            Self::InvalidEscape { offset } => {
                write!(f, "escape at offset {offset} does not have two hex digits")
            }
            Self::Base64 { offset, cause } => {
                write!(f, "base64 text at offset {offset} is refused: {cause}")
            }
            Self::OutputTooShort { needed, available } => {
                write!(
                    f,
                    "output of {available} bytes is shorter than the {needed} needed"
                )
            }
        }
    }
}

thin_rust_error::error_sources!(WordError, patterns Self::Base64 { cause, .. } => cause);

impl StructuredError for WordError {
    thin_rust_error::error_visit! {
        NotAnEncodedWord => "encoded-word-malformed" {},
        InvalidCharset { offset } => "encoded-word-invalid-charset" {
            "offset" => ByteCount(*offset as u128),
        },
        InvalidEncoding { offset } => "encoded-word-invalid-encoding" {
            "offset" => ByteCount(*offset as u128),
        },
        TooLong { length } => "encoded-word-too-long" {
            "length" => ByteCount(*length as u128),
        },
        EmptyText { offset } => "encoded-word-empty-text" {
            "offset" => ByteCount(*offset as u128),
        },
        InvalidText { offset, byte } => "encoded-word-invalid-text" {
            "offset" => ByteCount(*offset as u128),
            "byte" => Unsigned(u128::from(*byte)),
        },
        InvalidEscape { offset } => "encoded-word-invalid-escape" {
            "offset" => ByteCount(*offset as u128),
        },
        Base64 { offset, cause } => "encoded-word-base64" {
            "offset" => ByteCount(*offset as u128),
            "cause" => Cause(cause),
        },
        OutputTooShort { needed, available } => "encoded-word-output-too-short" {
            "needed" => ByteCount(*needed as u128),
            "available" => ByteCount(*available as u128),
        },
    }
}

/// A parsed encoded word that borrows its parts from the input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EncodedWord<'a> {
    charset: &'a [u8],
    encoding: Encoding,
    text: &'a [u8],
    text_start: usize,
}

impl<'a> EncodedWord<'a> {
    /// Parses one encoded word that spans all of `word`.
    ///
    /// # Errors
    ///
    /// Returns the first grammar refusal, with its offset in `word`.
    pub fn parse(word: &'a [u8]) -> Result<Self, WordError> {
        if word.len() > MAX_WORD {
            return Err(WordError::TooLong { length: word.len() });
        }
        if word.len() < 6 || &word[..2] != b"=?" || &word[word.len() - 2..] != b"?=" {
            return Err(WordError::NotAnEncodedWord);
        }
        let mut parts = word[2..word.len() - 2].splitn(3, |&byte| byte == b'?');
        let (Some(charset), Some(encoding), Some(text)) =
            (parts.next(), parts.next(), parts.next())
        else {
            return Err(WordError::NotAnEncodedWord);
        };
        validate_charset(charset)?;
        let encoding_start = CHARSET_START + charset.len() + 1;
        let encoding = match encoding {
            b"B" | b"b" => Encoding::Base64,
            b"Q" | b"q" => Encoding::QuotedPrintable,
            _ => {
                return Err(WordError::InvalidEncoding {
                    offset: encoding_start,
                });
            }
        };
        let text_start = encoding_start + 2;
        if text.is_empty() {
            return Err(WordError::EmptyText { offset: text_start });
        }
        let bad = |&byte: &u8| byte == b'?' || !byte.is_ascii_graphic();
        if let Some(index) = text.iter().position(bad) {
            return Err(WordError::InvalidText {
                offset: text_start + index,
                byte: text[index],
            });
        }
        Ok(Self {
            charset,
            encoding,
            text,
            text_start,
        })
    }

    /// The charset label, as the caller will interpret it.
    #[must_use]
    pub const fn charset(&self) -> &'a [u8] {
        self.charset
    }

    /// The encoding of the text.
    #[must_use]
    pub const fn encoding(&self) -> Encoding {
        self.encoding
    }

    /// The text as written, still encoded.
    ///
    /// RFC 2047 section 5 allows fewer characters in a comment or a phrase. A
    /// caller that reads a word there checks them here.
    #[must_use]
    pub const fn text(&self) -> &'a [u8] {
        self.text
    }

    /// The offset of [`text`](Self::text) in the word.
    #[must_use]
    pub const fn text_offset(&self) -> usize {
        self.text_start
    }

    /// The length of the decoded bytes, after checking all of the text.
    ///
    /// # Errors
    ///
    /// Returns the first refusal of the text, with its offset in the word.
    pub fn decoded_len(&self) -> Result<usize, WordError> {
        match self.encoding {
            Encoding::Base64 => thin_rust_base64::decoded_len(self.text, Whitespace::Refuse)
                .map_err(|cause| self.base64_refusal(cause)),
            Encoding::QuotedPrintable => {
                let mut len = 0;
                self.decode_q(|_| len += 1)?;
                Ok(len)
            }
        }
    }

    /// Writes the decoded bytes to the front of `output` and returns their
    /// length.
    ///
    /// # Errors
    ///
    /// Returns every refusal of [`decoded_len`](Self::decoded_len), and
    /// otherwise [`WordError::OutputTooShort`]. Nothing is written in either
    /// case.
    pub fn decode_to_slice(&self, output: &mut [u8]) -> Result<usize, WordError> {
        let needed = self.decoded_len()?;
        check_room(needed, output)?;
        match self.encoding {
            Encoding::Base64 => decode_to_slice(self.text, Whitespace::Refuse, output)
                .map_err(|cause| self.base64_refusal(cause)),
            Encoding::QuotedPrintable => {
                let mut slots = output.iter_mut();
                self.decode_q(|byte| {
                    if let Some(slot) = slots.next() {
                        *slot = byte;
                    }
                })?;
                Ok(needed)
            }
        }
    }

    const fn base64_refusal(&self, cause: Base64Error) -> WordError {
        WordError::Base64 {
            offset: self.text_start + cause.offset(),
            cause,
        }
    }

    /// Hands each byte of a `Q` text to `put`, in order.
    fn decode_q(&self, mut put: impl FnMut(u8)) -> Result<(), WordError> {
        let mut index = 0;
        while let Some(&byte) = self.text.get(index) {
            if byte == b'=' {
                let digit = |at: usize| self.text.get(at).copied().and_then(hex);
                let (Some(high), Some(low)) = (digit(index + 1), digit(index + 2)) else {
                    return Err(WordError::InvalidEscape {
                        offset: self.text_start + index,
                    });
                };
                put((high << 4) | low);
                index += 3;
            } else {
                put(if byte == b'_' { b' ' } else { byte });
                index += 1;
            }
        }
        Ok(())
    }
}

fn check_room(needed: usize, output: &[u8]) -> Result<(), WordError> {
    let available = output.len();
    if needed > available {
        return Err(WordError::OutputTooShort { needed, available });
    }
    Ok(())
}

/// Writes one encoded word to the front of `output` and returns its length.
///
/// A `Q` text uses only the characters that RFC 2047 section 5 allows in a
/// phrase, so the word is valid in every header context that admits one. The
/// caller splits longer text into several words, each holding whole characters
/// of the charset.
///
/// # Errors
///
/// Returns [`WordError::InvalidCharset`] when the charset is not a token,
/// [`WordError::EmptyText`] when `text` is empty, [`WordError::TooLong`] when
/// the word would exceed [`MAX_WORD`] characters, or
/// [`WordError::OutputTooShort`]. Nothing is written in any of these cases.
pub fn encode_word(
    charset: &[u8],
    encoding: Encoding,
    text: &[u8],
    output: &mut [u8],
) -> Result<usize, WordError> {
    validate_charset(charset)?;
    let text_start = CHARSET_START + charset.len() + 3;
    if text.is_empty() {
        return Err(WordError::EmptyText { offset: text_start });
    }
    let length = encoded_word_len(charset, encoding, text);
    if length > MAX_WORD {
        return Err(WordError::TooLong { length });
    }
    check_room(length, output)?;
    let word = &mut output[..length];
    word[..CHARSET_START].copy_from_slice(b"=?");
    word[CHARSET_START..text_start - 3].copy_from_slice(charset);
    word[text_start - 3..text_start].copy_from_slice(match encoding {
        Encoding::Base64 => b"?B?",
        Encoding::QuotedPrintable => b"?Q?",
    });
    let (encoded, close) = word[text_start..].split_at_mut(length - text_start - 2);
    close.copy_from_slice(b"?=");
    match encoding {
        Encoding::Base64 => {
            encode_to_slice(text, encoded).map_err(|cause| WordError::Base64 {
                offset: text_start,
                cause,
            })?;
        }
        Encoding::QuotedPrintable => {
            let mut at = 0;
            for &byte in text {
                if is_q_literal(byte) {
                    encoded[at] = if byte == b' ' { b'_' } else { byte };
                    at += 1;
                } else {
                    encoded[at] = b'=';
                    encoded[at + 1] = HEX[usize::from(byte >> 4)];
                    encoded[at + 2] = HEX[usize::from(byte & 15)];
                    at += 3;
                }
            }
        }
    }
    Ok(length)
}

/// Returns the length of the word that these inputs give, which may exceed
/// [`MAX_WORD`]. A length that does not fit in `usize` is `usize::MAX`.
#[must_use]
pub fn encoded_word_len(charset: &[u8], encoding: Encoding, text: &[u8]) -> usize {
    let text_len = match encoding {
        Encoding::Base64 => encoded_len(text.len()).unwrap_or(usize::MAX),
        Encoding::QuotedPrintable => text.iter().fold(0, |len: usize, &byte| {
            len.saturating_add(if is_q_literal(byte) { 1 } else { 3 })
        }),
    };
    // `=?`, `?`, the encoding, `?` and `?=` take seven characters.
    text_len.saturating_add(charset.len()).saturating_add(7)
}

/// The offset of the charset in a word.
const CHARSET_START: usize = 2;

const HEX: &[u8; 16] = b"0123456789ABCDEF";

/// Whether the `Q` writer gives `byte` one character. A space becomes `_`.
const fn is_q_literal(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b' ' | b'!' | b'*' | b'+' | b'-' | b'/')
}

/// Reads a hex digit in either letter case. RFC 2047 section 4.2 recommends
/// upper case and does not require it.
const fn hex(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        _ => None,
    }
}

/// Accepts a token of RFC 2047 section 2: printable ASCII other than space and
/// the `especials`, which include the backslash.
fn validate_charset(charset: &[u8]) -> Result<(), WordError> {
    let bad = |&byte: &u8| !byte.is_ascii_graphic() || b"()<>@,;:\\\"/[]?.=".contains(&byte);
    let index = if charset.is_empty() {
        Some(0)
    } else {
        charset.iter().position(bad)
    };
    index.map_or(Ok(()), |index| {
        Err(WordError::InvalidCharset {
            offset: CHARSET_START + index,
        })
    })
}
