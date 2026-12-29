// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Character classes.

use thin_rust_regex::unicode::CATEGORIES;

const PUNCTUATION: &[(u32, u32)] = category(b"P");
const SYMBOL: &[(u32, u32)] = category(b"S");
const SPACE: &[(u32, u32)] = category(b"Zs");
const LETTER: &[(u32, u32)] = category(b"L");
const NUMBER: &[(u32, u32)] = category(b"N");

/// Finds a general category. A missing one stops the build.
const fn category(name: &[u8]) -> &'static [(u32, u32)] {
    let mut row = 0;
    loop {
        let (found, ranges) = CATEGORIES[row];
        let found = found.as_bytes();
        let mut at = 0;
        while at < name.len() && at < found.len() && name[at] == found[at] {
            at += 1;
        }
        if at == name.len() && at == found.len() {
            return ranges;
        }
        row += 1;
    }
}

fn contains(ranges: &[(u32, u32)], c: char) -> bool {
    let after = ranges.partition_point(|&(first, _)| first <= u32::from(c));
    after > 0 && u32::from(c) <= ranges[after - 1].1
}

/// A Unicode whitespace character of CommonMark.
pub(crate) fn is_whitespace(c: char) -> bool {
    if c.is_ascii() {
        matches!(c, ' ' | '\t' | '\n' | '\x0c' | '\r')
    } else {
        contains(SPACE, c)
    }
}

/// A Unicode punctuation character of CommonMark, which includes the symbols.
pub(crate) fn is_punctuation(c: char) -> bool {
    if c.is_ascii() {
        c.is_ascii_punctuation()
    } else {
        contains(PUNCTUATION, c) || contains(SYMBOL, c)
    }
}

/// A letter or a number.
pub(crate) fn is_alphanumeric(c: char) -> bool {
    if c.is_ascii() {
        c.is_ascii_alphanumeric()
    } else {
        contains(LETTER, c) || contains(NUMBER, c)
    }
}

/// A whitespace character of GitHub Flavored Markdown.
pub(crate) const fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\x0b' | '\x0c' | '\r')
}
