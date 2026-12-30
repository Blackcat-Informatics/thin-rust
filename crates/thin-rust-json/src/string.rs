// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The body of a JSON string, without a document around it.
//!
//! [`unescape_into`] reads the characters between the quotation marks of a
//! string and writes the text they stand for. [`escape_pieces`] writes the text
//! that goes between the quotation marks of a string, one piece at a time, to a
//! sink that may refuse. [`escape_into`] is that writer with a buffer the caller
//! owns. The accounted forms admit each piece on a caller's
//! [`thin_rust_allocation::Memory`] before the buffer grows. Every form follows
//! the escape rules of RFC 8259 section 7 through one decoder and one encoder.

use alloc::borrow::Cow;
use alloc::string::String;
use core::fmt;

use thin_rust_allocation::{Admission, Memory, StorageError};
use thin_rust_error::{ErrorValue, ErrorVisitor, StructuredError};

use crate::read::{escape, plain_len};
use crate::{Error, Kind};

/// A refusal of an accounted decode: the body is malformed, or the caller's
/// account refused storage for a piece.
///
/// Offsets count from the start of the body, except from
/// [`RawText::decode_with_memory`](crate::RawText::decode_with_memory), where
/// they count from the start of the document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum AccountedError {
    /// The body is malformed. The error carries the byte offset of the fault.
    Json(Error),
    /// The account or the allocator refused storage for the piece of the body
    /// that starts at `offset`.
    Storage {
        /// The typed refusal of the account.
        error: StorageError,
        /// Byte offset at which the refused piece starts.
        offset: usize,
    },
}

impl From<Error> for AccountedError {
    fn from(error: Error) -> Self {
        Self::Json(error)
    }
}

impl AccountedError {
    // Moves an offset that counts from a body to one that counts from the
    // start of the source, where the body begins at `by`.
    pub(super) const fn shifted(self, by: usize) -> Self {
        match self {
            Self::Json(Error { kind, offset }) => Self::Json(Error {
                kind,
                offset: offset + by,
            }),
            Self::Storage { error, offset } => Self::Storage {
                error,
                offset: offset + by,
            },
        }
    }
}

impl fmt::Display for AccountedError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Json(error) => error.fmt(f),
            Self::Storage { error, offset } => {
                write!(f, "JSON storage at byte {offset}: {error}")
            }
        }
    }
}

impl core::error::Error for AccountedError {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::Json(error) => Some(error),
            Self::Storage { error, .. } => Some(error),
        }
    }
}

impl StructuredError for AccountedError {
    fn visit<'a>(&'a self, visitor: &mut dyn ErrorVisitor<'a>) {
        match self {
            Self::Json(error) => error.visit(visitor),
            Self::Storage { error, offset } => {
                visitor.variant("json-storage");
                visitor.value(Some("offset"), ErrorValue::ByteCount(*offset as u128));
                visitor.value(Some("cause"), ErrorValue::Cause(error));
            }
        }
    }
}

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
/// non-hexadecimal digit in `\u` are refused the same way. Returns
/// [`Kind::Allocation`] when `out` cannot grow. A refusal leaves `out` as it was.
pub fn unescape_into(body: &str, out: &mut String) -> Result<(), Error> {
    let start = out.len();
    let result = decode_pieces(body, |part, _start, end| push(out, part, end));
    if result.is_err() {
        out.truncate(start);
    }
    result
}

/// Appends the text of a JSON string body to `out`, admitting each piece on
/// `memory` before the buffer grows.
///
/// It decodes the same bodies as [`unescape_into`] and refuses the same ones,
/// with the same byte offsets. A refused admission reports
/// [`AccountedError::Storage`] at the body offset where the refused piece starts.
/// A refusal leaves the text of `out` as it was. Capacity that `out` gained
/// before the refusal stays in `out` and stays admitted.
///
/// A nonempty `out` must already be admitted by `memory`, as
/// [`Memory::push_str`] requires.
///
/// # Errors
///
/// Returns [`AccountedError::Json`] for a malformed body, and
/// [`AccountedError::Storage`] for a refused admission or allocation.
pub fn unescape_into_with_memory<S: Admission + ?Sized>(
    body: &str,
    out: &mut String,
    memory: &mut Memory<'_, S>,
) -> Result<(), AccountedError> {
    let start = out.len();
    let result = decode_pieces(body, |part, start, _end| admit(memory, out, part, start));
    if result.is_err() {
        out.truncate(start);
    }
    result
}

/// Returns the text of a JSON string body, borrowed when it has no escape.
///
/// A body without a backslash, a quotation mark or a control character admits
/// nothing and returns [`Cow::Borrowed`]. Any other body is decoded as
/// [`unescape_into_with_memory`] decodes it into a new string.
///
/// # Errors
///
/// Returns the same refusals as [`unescape_into_with_memory`]. A refusal
/// destroys the new string and asks its account to release what it admitted;
/// an account that refuses the release keeps that admission.
pub fn unescape_with_memory<'a, S: Admission + ?Sized>(
    body: &'a str,
    memory: &mut Memory<'_, S>,
) -> Result<Cow<'a, str>, AccountedError> {
    if plain_len(body.as_bytes()) == body.len() {
        return Ok(Cow::Borrowed(body));
    }
    memory.try_scope(|memory| {
        let mut owned = String::new();
        unescape_into_with_memory(body, &mut owned, memory)?;
        Ok(Cow::Owned(owned))
    })
}

/// Decodes `body` and gives each decoded piece to `emit` with the body offsets
/// where that piece starts and ends. This is the one decoder of every form above.
fn decode_pieces<E: From<Error>>(
    body: &str,
    mut emit: impl FnMut(&str, usize, usize) -> Result<(), E>,
) -> Result<(), E> {
    let bytes = body.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        let plain = at + plain_len(&bytes[at..]);
        emit(run(body, at, plain)?, at, plain)?;
        at = plain;
        if at == bytes.len() {
            break;
        }
        if bytes[at] != b'\\' {
            return Err(Error {
                kind: Kind::Syntax,
                offset: at,
            }
            .into());
        }
        let start = at;
        at += 1;
        let ch = escape(bytes, &mut at)?;
        let mut buffer = [0; 4];
        emit(ch.encode_utf8(&mut buffer), start, at)?;
    }
    Ok(())
}

/// Writes the body of a JSON string that encodes `text` to `emit`, one piece at
/// a time, without the quotation marks.
///
/// The pieces concatenate to the same body that [`crate::Writer`] writes for a
/// string: the short escapes `\"`, `\\`, `\n`, `\r`, `\t`, `\b` and `\f`, a
/// lowercase `\u00xx` for every other control character below U+0020, and
/// every other character as it is. A piece is never empty.
///
/// The first refusal of `emit` stops the writer, and that refusal is returned
/// unchanged. The caller keeps its own error type.
///
/// # Errors
///
/// Returns the first error that `emit` returns.
pub fn escape_pieces<E>(text: &str, mut emit: impl FnMut(&str) -> Result<(), E>) -> Result<(), E> {
    let bytes = text.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        let plain = at + plain_len(&bytes[at..]);
        if plain > at {
            emit(span(text, at, plain))?;
        }
        at = plain;
        let Some(&byte) = bytes.get(at) else {
            break;
        };
        emit(escape_byte(byte))?;
        at += 1;
    }
    Ok(())
}

/// Appends the body of a JSON string that encodes `text` to `out`, without the
/// quotation marks.
///
/// This is [`escape_pieces`] with a buffer the caller owns; the spelling is
/// the same.
///
/// # Errors
///
/// Returns [`Kind::Allocation`] when `out` cannot grow. The offset is relative
/// to the start of the text that this call appends. A refusal leaves `out` as
/// it was.
pub fn escape_into(text: &str, out: &mut String) -> Result<(), Error> {
    let start = out.len();
    let result = escape_pieces(text, |piece| {
        let offset = out.len() - start;
        push(out, piece, offset)
    });
    if result.is_err() {
        out.truncate(start);
    }
    result
}

/// The spelling of one byte that [`escape_pieces`] finds between two plain runs:
/// a quotation mark, a backslash or a control character below U+0020.
fn escape_byte(byte: u8) -> &'static str {
    match byte {
        b'"' => "\\\"",
        b'\\' => "\\\\",
        b'\n' => "\\n",
        b'\r' => "\\r",
        b'\t' => "\\t",
        8 => "\\b",
        12 => "\\f",
        // `plain_len` stops only at the bytes below U+0020, `"` and `\\`,
        // so every other byte that reaches this arm is a control character.
        control => CONTROL_ESCAPES[usize::from(control)],
    }
}

/// The `\u00xx` spelling of every control character, indexed by its byte. The
/// short forms have entries too, and `escape_byte` never reads them.
const CONTROL_ESCAPES: [&str; 32] = [
    "\\u0000", "\\u0001", "\\u0002", "\\u0003", "\\u0004", "\\u0005", "\\u0006", "\\u0007",
    "\\u0008", "\\u0009", "\\u000a", "\\u000b", "\\u000c", "\\u000d", "\\u000e", "\\u000f",
    "\\u0010", "\\u0011", "\\u0012", "\\u0013", "\\u0014", "\\u0015", "\\u0016", "\\u0017",
    "\\u0018", "\\u0019", "\\u001a", "\\u001b", "\\u001c", "\\u001d", "\\u001e", "\\u001f",
];

/// The text from `from` to `to` of a decoded body. A body offset that
/// `plain_len` reports lies on a character boundary, since the byte that ends
/// a run is ASCII.
fn run(text: &str, from: usize, to: usize) -> Result<&str, Error> {
    text.get(from..to).ok_or(Error {
        kind: Kind::Syntax,
        offset: from,
    })
}

/// The text from `from` to `to`. `from` is zero or follows an ASCII byte, and
/// `to` is the position of an ASCII byte or the end of `text`, so both lie on a
/// character boundary.
#[expect(
    clippy::expect_used,
    reason = "INVARIANT: a plain run starts at zero or after an ASCII byte and ends at one or at the end"
)]
fn span(text: &str, from: usize, to: usize) -> &str {
    text.get(from..to)
        .expect("INVARIANT: the ends of a plain run lie on character boundaries")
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

/// Appends `part` to `out` through the caller's account, which admits the
/// growth before it happens. `offset` locates a refused piece in the body.
fn admit<S: Admission + ?Sized>(
    memory: &mut Memory<'_, S>,
    out: &mut String,
    part: &str,
    offset: usize,
) -> Result<(), AccountedError> {
    memory
        .push_str(out, part)
        .map_err(|error: StorageError| AccountedError::Storage { error, offset })
}
