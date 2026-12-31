// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The control spelling of a JSON string body: every control scalar is escaped.

use alloc::string::String;

use crate::Error;

/// The lowercase hexadecimal digits of the `\u00xx` escape, in ASCII.
const HEX_DIGITS: &[u8; 16] = b"0123456789abcdef";

/// Writes the body of a JSON string that encodes `text` in the control spelling to
/// `emit`, without the quotation marks.
///
/// The spelling writes `\"`, `\\`, `\n`, `\r` and `\t` as the short escapes. It writes
/// every other scalar of the Unicode general category `Cc` as `\u` and four lowercase
/// hexadecimal digits, so BACKSPACE and FORM FEED take the `\u0008` and `\u000c` forms,
/// and DEL and the C1 controls (U+0080 to U+009F) are escaped too. Every other scalar is
/// written as itself, U+2028 and U+2029 included, and `/` is never escaped.
///
/// Each escape is passed to `emit` as one piece, and each run of other text as one piece.
/// A piece is never empty. The pieces concatenate to the body that
/// [`escape_controls_into`] appends.
///
/// # Errors
///
/// Returns the first error that `emit` returns. Pieces already passed to `emit` are not
/// taken back.
pub fn escape_controls_pieces<E>(
    text: &str,
    mut emit: impl FnMut(&str) -> Result<(), E>,
) -> Result<(), E> {
    let mut rest = text;
    while !rest.is_empty() {
        let plain = rest.find(needs_escape).unwrap_or(rest.len());
        let (run, tail) = rest.split_at(plain);
        if !run.is_empty() {
            emit(run)?;
        }
        let Some(ch) = tail.chars().next() else {
            break;
        };
        let (_, after) = tail.split_at(ch.len_utf8());
        match ch {
            '"' => emit("\\\"")?,
            '\\' => emit("\\\\")?,
            '\n' => emit("\\n")?,
            '\r' => emit("\\r")?,
            '\t' => emit("\\t")?,
            _ => emit(control_escape(ch).as_str())?,
        }
        rest = after;
    }
    Ok(())
}

/// Whether a scalar is written as an escape: a quotation mark, a backslash or a control.
fn needs_escape(ch: char) -> bool {
    matches!(ch, '"' | '\\') || ch.is_control()
}

/// The six-byte `\u00xx` escape of a control scalar, which is at most U+009F.
fn control_escape(ch: char) -> ControlEscape {
    let code = u32::from(ch);
    // Proof: the scalar is a control, so it is at most U+009F and both nibbles are
    // below 16, and every byte written is ASCII.
    let high = usize::try_from((code >> 4) & 0xf)
        .unwrap_or_else(|_| unreachable!("a masked nibble fits usize"));
    let low =
        usize::try_from(code & 0xf).unwrap_or_else(|_| unreachable!("a masked nibble fits usize"));
    let (high, low) = (HEX_DIGITS[high], HEX_DIGITS[low]);
    ControlEscape([b'\\', b'u', b'0', b'0', high, low])
}

/// One `\u00xx` escape as bytes, which [`ControlEscape::as_str`] reads as text.
struct ControlEscape([u8; 6]);

impl ControlEscape {
    fn as_str(&self) -> &str {
        // Proof: every byte of the array is ASCII, so it is valid UTF-8.
        core::str::from_utf8(&self.0).unwrap_or_else(|_| unreachable!("an ASCII escape"))
    }
}

/// Appends the body of a JSON string that encodes `text` in the control spelling to
/// `out`, without the quotation marks. See [`escape_controls_pieces`] for the spelling.
///
/// # Errors
///
/// Returns [`crate::Kind::Allocation`] when `out` cannot grow. The offset is relative to
/// the start of the text that this call appends. A refusal leaves `out` as it was.
pub fn escape_controls_into(text: &str, out: &mut String) -> Result<(), Error> {
    let start = out.len();
    let result = escape_controls_pieces(text, |piece| {
        let offset = out.len() - start;
        out.try_reserve(piece.len()).map_err(|_allocation| Error {
            kind: crate::Kind::Allocation,
            offset,
        })?;
        out.push_str(piece);
        Ok(())
    });
    if result.is_err() {
        out.truncate(start);
    }
    result
}
