// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use crate::{Form, scan};
use alloc::string::String;
use thin_rust_byte_search::find_byte;

/// Append `text` to `out` as a basic string on one line, with its quotation
/// marks.
///
/// A quotation mark, a backslash and each control character are escaped, with
/// the short form where the grammar has one of `\b`, `\t`, `\n`, `\f` and `\r`,
/// and otherwise as `\u` with four uppercase digits. Every other character
/// stays as it is. The result is the source of a scalar of the kind
/// [`BasicString`](crate::ScalarKind::BasicString) and of a key segment of the
/// form [`Form::Basic`].
pub fn push_string(out: &mut String, text: &str) {
    let bytes = text.as_bytes();
    out.push('"');
    let mut from = 0;
    while from < bytes.len() {
        let end = scan::plain(bytes, from, b'"', b'\\');
        // That search passes U+007F, so look for it in the run that it gave.
        while let Some(offset) = find_byte(&bytes[from..end], 0x7f) {
            out.push_str(scan::slice(text, from, from + offset));
            push_escape(out, 0x7f);
            from += offset + 1;
        }
        out.push_str(scan::slice(text, from, end));
        if let Some(&byte) = bytes.get(end) {
            push_escape(out, byte);
        }
        from = end + 1;
    }
    out.push('"');
}

fn push_escape(out: &mut String, byte: u8) {
    const DIGITS: &[u8; 16] = b"0123456789ABCDEF";
    out.push('\\');
    match byte {
        b'"' | b'\\' => out.push(byte.into()),
        0x08 => out.push('b'),
        b'\t' => out.push('t'),
        b'\n' => out.push('n'),
        0x0c => out.push('f'),
        b'\r' => out.push('r'),
        _ => {
            out.push_str("u00");
            out.push(DIGITS[usize::from(byte >> 4)].into());
            out.push(DIGITS[usize::from(byte & 15)].into());
        }
    }
}

/// Append `text` to `out` as a key segment and give the form that was used.
///
/// The text itself is the segment if it is a bare key: one or more ASCII
/// letters, digits, `-` and `_`. Every other text, also the empty one, is
/// written as [`push_string`] writes it.
pub fn push_key(out: &mut String, text: &str) -> Form {
    if !text.is_empty() && scan::bare_key_end(text.as_bytes(), 0) == text.len() {
        out.push_str(text);
        Form::Bare
    } else {
        push_string(out, text);
        Form::Basic
    }
}
