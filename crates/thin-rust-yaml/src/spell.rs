// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The spelling of tags, anchors and quoted characters.

use crate::scalar::find;
use thin_rust_hex::byte_digits_upper;

/// The namespace of the secondary handle `!!` (6.8.2.1).
const SECONDARY: &str = "tag:yaml.org,2002:";

/// The text before, inside and after a tag as written, or `None` for an invalid tag.
pub(crate) fn tag(tag: &str) -> Option<[&str; 3]> {
    if tag == "!" {
        return Some(["", tag, ""]);
    }
    if let Some(suffix) = tag.strip_prefix(SECONDARY)
        && is_suffix(suffix)
    {
        return Some(["!!", suffix, ""]);
    }
    if let Some(suffix) = tag.strip_prefix('!')
        && is_suffix(suffix)
    {
        return Some(["!", suffix, ""]);
    }
    let valid = is_uri_text(tag.as_bytes()) && (tag.starts_with('!') || has_scheme(tag));
    valid.then_some(["!<", tag, ">"])
}

/// `ns-tag-char+` [40]. A `%` is left to the verbatim form: a reader decodes it in a
/// shorthand and keeps it there.
fn is_suffix(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|byte| is_uri_byte(byte) && !matches!(byte, b'!' | b',' | b'[' | b']'))
}

/// `ns-uri-char*` [39].
fn is_uri_text(mut text: &[u8]) -> bool {
    while let Some((&first, rest)) = text.split_first() {
        text = match (first, rest) {
            (b'%', [high, low, rest @ ..])
                if high.is_ascii_hexdigit() && low.is_ascii_hexdigit() =>
            {
                rest
            }
            _ if is_uri_byte(first) => rest,
            _ => return false,
        };
    }
    true
}

const fn is_uri_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric()
        || matches!(
            byte,
            b'-' | b'#'
                | b';'
                | b'/'
                | b'?'
                | b':'
                | b'@'
                | b'&'
                | b'='
                | b'+'
                | b'$'
                | b','
                | b'_'
                | b'.'
                | b'!'
                | b'~'
                | b'*'
                | b'\''
                | b'('
                | b')'
                | b'['
                | b']'
        )
}

/// A global tag is a URI, and a URI begins with a scheme.
fn has_scheme(tag: &str) -> bool {
    tag.split_once(':').is_some_and(|(scheme, _)| {
        scheme.starts_with(|first: char| first.is_ascii_alphabetic())
            && scheme
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'-' | b'.'))
    })
}

/// `ns-anchor-char+` [102, 103].
pub(crate) fn is_anchor(name: &str) -> bool {
    !name.is_empty()
        && name.chars().all(|each| match each {
            ' ' | ',' | '[' | ']' | '{' | '}' | '\u{FEFF}' | '\u{FFFE}' | '\u{FFFF}' => false,
            '\u{85}' => true,
            _ => !each.is_control(),
        })
}

/// An escape in a double-quoted scalar (5.7).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Escape {
    bytes: [u8; 6],
    len: usize,
}

impl Escape {
    /// The escape of a character that cannot stand in the quotes as it is.
    pub(crate) fn of(each: char) -> Option<Self> {
        let short = match each {
            '\0' => b'0',
            '\u{7}' => b'a',
            '\u{8}' => b'b',
            '\t' => b't',
            '\n' => b'n',
            '\u{B}' => b'v',
            '\u{C}' => b'f',
            '\r' => b'r',
            '\u{1B}' => b'e',
            '"' => b'"',
            '\\' => b'\\',
            '\u{85}' => b'N',
            '\u{2028}' => b'L',
            '\u{2029}' => b'P',
            '\u{FEFF}' | '\u{FFFE}' | '\u{FFFF}' => {
                let [_, _, high, low] = u32::from(each).to_be_bytes();
                let ([a, b], [c, d]) = (byte_digits_upper(high), byte_digits_upper(low));
                return Some(Self {
                    bytes: [b'\\', b'u', a, b, c, d],
                    len: 6,
                });
            }
            _ if each.is_control() => {
                // A control character is below U+00A0.
                let [_, _, _, low] = u32::from(each).to_be_bytes();
                let [a, b] = byte_digits_upper(low);
                return Some(Self {
                    bytes: [b'\\', b'x', a, b, 0, 0],
                    len: 4,
                });
            }
            _ => return None,
        };
        Some(Self {
            bytes: [b'\\', short, 0, 0, 0, 0],
            len: 2,
        })
    }

    pub(crate) fn as_str(&self) -> &str {
        // Every byte is ASCII.
        core::str::from_utf8(&self.bytes[..self.len]).unwrap_or_default()
    }
}

/// Whether the byte may begin a character that [`Escape::of`] escapes.
const ESCAPABLE: [bool; 256] = {
    let mut table = [false; 256];
    let mut at = 0;
    while at < 32 {
        table[at] = true;
        at += 1;
    }
    let others = b"\"\\\x7F\xC2\xE2\xEF";
    at = 0;
    while at < others.len() {
        table[others[at] as usize] = true;
        at += 1;
    }
    table
};

/// Split the text at its first character with an escape: the text before it, the escape
/// and the rest. Without one, all of the text comes first.
pub(crate) fn next_escape(text: &str) -> (&str, Option<(Escape, &str)>) {
    let mut from = 0;
    while let Some(at) = find(text.as_bytes(), from, &ESCAPABLE) {
        if let Some((before, rest)) = text.split_at_checked(at)
            && let Some(each) = rest.chars().next()
            && let Some(escape) = Escape::of(each)
        {
            let (_, rest) = rest.split_at(each.len_utf8());
            return (before, Some((escape, rest)));
        }
        from = at + 1;
    }
    (text, None)
}

/// The characters that the text takes between double quotes.
pub(crate) fn escaped_chars(text: &str) -> usize {
    text.chars()
        .map(|each| Escape::of(each).map_or(1, |escape| escape.len))
        .sum()
}
