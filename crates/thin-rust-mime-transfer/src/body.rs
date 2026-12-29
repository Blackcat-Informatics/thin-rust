// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The Base64 content transfer encoding of RFC 2045, section 6.8.

use thin_rust_base64::{
    Base64Decoder, Base64Error, Whitespace, decode_to_slice, decoded_len, encode_to_slice,
    encoded_len,
};

/// Longest line of an encoded body, without its CRLF.
pub const MAX_BODY_LINE: usize = 76;

/// The number of bytes that fill one line.
const LINE_BYTES: usize = MAX_BODY_LINE / 4 * 3;

/// Characters read in one step, and the bytes they stand for at most.
const PIECE: usize = 256;
const PIECE_BYTES: usize = PIECE / 4 * 3;

/// What a reader does with a character that is neither in the Base64 alphabet,
/// nor `=`, nor space, tab, CR or LF.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Foreign {
    /// Skip it, as RFC 2045 requires of decoding software.
    Ignore,
    /// Refuse the body with [`Base64Error::InvalidByte`]. RFC 2045 allows this
    /// rejection because such a character probably shows a transmission error.
    Refuse,
}

/// The exact length that [`encode_base64_body`] writes for `len` bytes, or
/// `None` when it does not fit in `usize`.
#[must_use]
pub const fn base64_body_encoded_len(len: usize) -> Option<usize> {
    let Some(characters) = encoded_len(len) else {
        return None;
    };
    let breaks = len.div_ceil(LINE_BYTES).saturating_sub(1);
    // One break of two characters follows 76 characters, so this cannot overflow.
    characters.checked_add(breaks * 2)
}

/// Writes the padded Base64 body of `bytes` to the front of `output` and
/// returns its length.
///
/// CRLF separates lines of [`MAX_BODY_LINE`] characters. No CRLF follows the
/// last line. The caller converts the line breaks of text to CRLF first.
///
/// # Errors
///
/// [`Base64Error::OutputTooShort`] when `output` is shorter than
/// [`base64_body_encoded_len`], and [`Base64Error::LengthOverflow`] when that
/// length does not fit in `usize`. Nothing is written in either case.
pub fn encode_base64_body(bytes: &[u8], output: &mut [u8]) -> Result<usize, Base64Error> {
    let needed = base64_body_encoded_len(bytes.len()).ok_or(Base64Error::LengthOverflow)?;
    check_room(needed, output)?;
    let mut written = 0;
    for (index, line) in bytes.chunks(LINE_BYTES).enumerate() {
        if index > 0 {
            output[written..written + 2].copy_from_slice(b"\r\n");
            written += 2;
        }
        written += encode_to_slice(line, &mut output[written..])?;
    }
    Ok(written)
}

/// The number of bytes that `text` stands for, after checking all of it.
///
/// # Errors
///
/// Every [`Base64Error`] that describes the text. The offset counts from the
/// start of `text`, ignored characters included.
pub fn base64_body_decoded_len(text: &[u8], foreign: Foreign) -> Result<usize, Base64Error> {
    match foreign {
        Foreign::Refuse => decoded_len(text, Whitespace::Skip),
        Foreign::Ignore => {
            let mut len = 0;
            decode_ignoring(text, |piece| len += piece.len())?;
            Ok(len)
        }
    }
}

/// Decodes a whole body to the front of `output` and returns the number of
/// bytes written.
///
/// Spaces, tabs and line breaks are skipped wherever they stand, and a line may
/// have any length. Data after the padding is refused.
///
/// # Errors
///
/// Every refusal of [`base64_body_decoded_len`], and otherwise
/// [`Base64Error::OutputTooShort`]. Nothing is written in either case.
pub fn decode_base64_body(
    text: &[u8],
    foreign: Foreign,
    output: &mut [u8],
) -> Result<usize, Base64Error> {
    match foreign {
        Foreign::Refuse => decode_to_slice(text, Whitespace::Skip, output),
        Foreign::Ignore => {
            check_room(base64_body_decoded_len(text, foreign)?, output)?;
            let mut written = 0;
            decode_ignoring(text, |piece| {
                output[written..written + piece.len()].copy_from_slice(piece);
                written += piece.len();
            })?;
            Ok(written)
        }
    }
}

fn check_room(needed: usize, output: &[u8]) -> Result<(), Base64Error> {
    let available = output.len();
    if needed > available {
        return Err(Base64Error::OutputTooShort { needed, available });
    }
    Ok(())
}

/// Whether the Base64 reader takes `byte` itself.
fn is_admitted(byte: u8) -> bool {
    byte.is_ascii_alphanumeric()
        || matches!(byte, b'+' | b'/' | b'=' | b' ' | b'\t' | b'\r' | b'\n')
}

/// Decodes `text` without its foreign characters and hands each decoded piece
/// to `put`, in order.
fn decode_ignoring(text: &[u8], mut put: impl FnMut(&[u8])) -> Result<(), Base64Error> {
    let mut reader = Base64Decoder::new(Whitespace::Skip);
    let mut bytes = [0; PIECE_BYTES];
    for run in text.split(|&byte| !is_admitted(byte)) {
        for piece in run.chunks(PIECE) {
            let len = reader
                .feed(piece, &mut bytes)
                .map_err(|refusal| in_text(refusal, text))?;
            put(&bytes[..len]);
        }
    }
    reader.finish().map_err(|refusal| in_text(refusal, text))
}

/// Moves the offset of a refusal from the characters that the reader saw to
/// `text`.
fn in_text(refusal: Base64Error, text: &[u8]) -> Base64Error {
    let place = |seen: usize| {
        text.iter()
            .enumerate()
            .filter(|&(_, &byte)| is_admitted(byte))
            .nth(seen)
            .map_or(text.len(), |(offset, _)| offset)
    };
    match refusal {
        Base64Error::MisplacedPadding { offset } => Base64Error::MisplacedPadding {
            offset: place(offset),
        },
        Base64Error::NonzeroUnusedBits { offset } => Base64Error::NonzeroUnusedBits {
            offset: place(offset),
        },
        Base64Error::TrailingData { offset } => Base64Error::TrailingData {
            offset: place(offset),
        },
        Base64Error::IncompleteGroup { offset } => Base64Error::IncompleteGroup {
            offset: place(offset),
        },
        // The rest carry no offset that skipping a character moves: a foreign
        // byte never reaches the reader and every piece has room.
        other => other,
    }
}
