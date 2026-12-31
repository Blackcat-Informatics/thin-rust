// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The writer's second spelling of a JSON string body, which escapes every control
//! scalar.
//!
//! The spelling writes `\"`, `\\`, `\n`, `\r` and `\t`, and writes every other scalar
//! of the Unicode general category `Cc` as `\u` and four lowercase hexadecimal digits.
//! That covers the C0 controls, which include BACKSPACE and FORM FEED, and DEL and the
//! C1 controls. Every other scalar, U+2028 and U+2029 included, is written as itself.

use alloc::string::String;

use crate::Error;

/// The lowercase hexadecimal digits, one per piece, so an escape is written without
/// formatting.
const HEX_DIGITS: [&str; 16] = [
    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "a", "b", "c", "d", "e", "f",
];

/// Writes the body of a JSON string that encodes `text` in the control spelling to
/// `emit`, one piece at a time, without the quotation marks.
///
/// The pieces concatenate to the body that [`escape_controls_into`] writes. A piece is
/// never empty.
///
/// # Errors
///
/// Returns the first error that `emit` returns. Pieces already passed to `emit` are
/// not taken back.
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
            _ => {
                // Proof: a control scalar is at most U+009F, so each nibble is below 16.
                let code = u32::from(ch);
                let high = usize::try_from((code >> 4) & 0xf)
                    .unwrap_or_else(|_| unreachable!("a masked nibble fits usize"));
                let low = usize::try_from(code & 0xf)
                    .unwrap_or_else(|_| unreachable!("a masked nibble fits usize"));
                emit("\\u00")?;
                emit(HEX_DIGITS[high])?;
                emit(HEX_DIGITS[low])?;
            }
        }
        rest = after;
    }
    Ok(())
}

/// Whether a scalar is written as an escape: a quotation mark, a backslash or a control.
fn needs_escape(ch: char) -> bool {
    matches!(ch, '"' | '\\') || ch.is_control()
}

/// Appends the body of a JSON string that encodes `text` in the control spelling to
/// `out`, without the quotation marks.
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
