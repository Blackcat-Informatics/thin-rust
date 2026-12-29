// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The body of a JSON string, without a document around it.
//!
//! [`unescape_into`] reads the characters between the quotation marks of a
//! string and writes the text they stand for. [`escape_into`] writes the text
//! that goes between the quotation marks of a string. Both use the escape rules
//! of RFC 8259 section 7, and both write into a buffer that the caller owns.

use alloc::string::String;

use crate::read::{escape, plain_len};
use crate::{Error, Kind};

/// Appends the text of a JSON string body to `out`.
///
/// `body` holds the characters between the quotation marks: every escape of
/// RFC 8259 section 7 is decoded, including a surrogate pair written as two
/// `\u` escapes. A raw quotation mark, a raw control character below U+0020 or
/// an escape that stops at the end of `body` is refused.
///
/// # Errors
///
/// Returns [`Kind::Syntax`] at the byte offset of the fault within `body`. The
/// offset is the length of `body` when an escape is cut short, and more input
/// may complete it. The same offset also marks a complete escape at the end of
/// `body` that is invalid, such as a lone surrogate, so the offset alone does
/// not prove truncation. A lone surrogate, an unknown escape and a
/// non-hexadecimal digit in `\u` are refused the same way. Returns [`Kind::Allocation`] when `out` cannot grow.
/// A refusal leaves `out` as it was.
pub fn unescape_into(body: &str, out: &mut String) -> Result<(), Error> {
    let start = out.len();
    let result = unescape_body(body, out);
    if result.is_err() {
        out.truncate(start);
    }
    result
}

fn unescape_body(body: &str, out: &mut String) -> Result<(), Error> {
    let bytes = body.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        let plain = at + plain_len(&bytes[at..]);
        push(out, run(body, at, plain)?, plain)?;
        at = plain;
        if at == bytes.len() {
            break;
        }
        if bytes[at] != b'\\' {
            return Err(Error {
                kind: Kind::Syntax,
                offset: at,
            });
        }
        at += 1;
        let ch = escape(bytes, &mut at)?;
        let mut buffer = [0; 4];
        push(out, ch.encode_utf8(&mut buffer), at)?;
    }
    Ok(())
}

/// Appends the body of a JSON string that encodes `text` to `out`, without the
/// quotation marks.
///
/// The output is the same as the body that [`crate::Writer`] writes for a
/// string: the short escapes `\"`, `\\`, `\n`, `\r`, `\t`, `\b` and `\f`, a
/// lowercase `\u00xx` for every other control character below U+0020, and
/// every other character as it is.
///
/// # Errors
///
/// Returns [`Kind::Allocation`] when `out` cannot grow. The offset is relative
/// to the start of the text that this call appends. A refusal leaves `out` as
/// it was.
pub fn escape_into(text: &str, out: &mut String) -> Result<(), Error> {
    let start = out.len();
    let result = escape_body(text, out, start);
    if result.is_err() {
        out.truncate(start);
    }
    result
}

fn escape_body(text: &str, out: &mut String, start: usize) -> Result<(), Error> {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let bytes = text.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        let plain = at + plain_len(&bytes[at..]);
        push(out, run(text, at, plain)?, out.len() - start)?;
        at = plain;
        if at == bytes.len() {
            break;
        }
        let byte = bytes[at];
        let short = match byte {
            b'"' => "\\\"",
            b'\\' => "\\\\",
            b'\n' => "\\n",
            b'\r' => "\\r",
            b'\t' => "\\t",
            8 => "\\b",
            12 => "\\f",
            _ => "",
        };
        if short.is_empty() {
            let code = [
                b'\\',
                b'u',
                b'0',
                b'0',
                HEX[usize::from(byte >> 4)],
                HEX[usize::from(byte & 0xf)],
            ];
            let written = core::str::from_utf8(&code).map_err(|_utf8| Error {
                kind: Kind::Utf8,
                offset: out.len() - start,
            })?;
            push(out, written, out.len() - start)?;
        } else {
            push(out, short, out.len() - start)?;
        }
        at += 1;
    }
    Ok(())
}

/// The text from `from` to `to`. Both ends lie on a character boundary, since
/// the bytes that end a run are ASCII.
fn run(text: &str, from: usize, to: usize) -> Result<&str, Error> {
    text.get(from..to).ok_or(Error {
        kind: Kind::Syntax,
        offset: from,
    })
}

/// Appends `part` to `out`, reserving its room first. `offset` locates a
/// refusal of the allocator.
fn push(out: &mut String, part: &str, offset: usize) -> Result<(), Error> {
    out.try_reserve(part.len()).map_err(|_allocation| Error {
        kind: Kind::Allocation,
        offset,
    })?;
    out.push_str(part);
    Ok(())
}
