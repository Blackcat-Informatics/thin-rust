// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Quoting of text for use in a pattern.

use alloc::string::String;

/// Returns a pattern that, outside verbose mode, matches exactly `text`.
///
/// Each of `\ . * + ? ( ) | [ ] { } ^ $ # & - ~` is preceded by one
/// backslash. Every other character is copied unchanged.
#[must_use]
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    escape_into(text, &mut out);
    out
}

/// Appends to `out` a pattern that, outside verbose mode, matches exactly
/// `text`.
///
/// The existing content of `out` is kept. Quoting follows [`escape`].
pub fn escape_into(text: &str, out: &mut String) {
    out.reserve(text.len());
    for c in text.chars() {
        if needs_escape(c) {
            out.push('\\');
        }
        out.push(c);
    }
}

/// Whether `c` carries meaning in the pattern grammar.
fn needs_escape(c: char) -> bool {
    matches!(
        c,
        '\\' | '.'
            | '*'
            | '+'
            | '?'
            | '('
            | ')'
            | '|'
            | '['
            | ']'
            | '{'
            | '}'
            | '^'
            | '$'
            | '#'
            | '&'
            | '-'
            | '~'
    )
}

#[cfg(test)]
mod tests {
    use super::{escape, escape_into};
    use alloc::string::String;

    /// Every character of the grammar gains one backslash, others none.
    #[test]
    fn quotes_exactly_the_grammar_characters() {
        assert_eq!(
            escape(r"\.*+?()|[]{}^$#&-~"),
            r"\\\.\*\+\?\(\)\|\[\]\{\}\^\$\#\&\-\~"
        );
        let plain = "aZ09 _\t\n!\"%',/:;<=>@`é€🦀";
        assert_eq!(escape(plain), plain);
    }

    /// Appending keeps what the buffer already holds.
    #[test]
    fn appends_without_clearing() {
        let mut out = String::from("^.");
        escape_into("a.b", &mut out);
        assert_eq!(out, r"^.a\.b");
    }
}
