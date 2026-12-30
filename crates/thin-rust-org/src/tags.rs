// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The tags at the end of a heading.

use thin_rust_regex::unicode::CATEGORIES;

/// Whether `character` belongs in a tag: a letter, a mark, a decimal digit or a letter
/// number by its general category, or one of `_@#%`.
fn is_tag_character(character: char) -> bool {
    if character.is_ascii() {
        return character.is_ascii_alphanumeric() || matches!(character, '_' | '@' | '#' | '%');
    }
    let scalar = u32::from(character);
    CATEGORIES
        .iter()
        .filter(|(name, _)| matches!(*name, "L" | "M" | "Nd" | "Nl"))
        .any(|(_, ranges)| {
            let after = ranges.partition_point(|&(first, _)| first <= scalar);
            after > 0 && ranges[after - 1].1 >= scalar
        })
}

/// Whether `word` is two colons around at least one tag character or colon.
pub(crate) fn is_tag_run(word: &str) -> bool {
    word.strip_prefix(':')
        .and_then(|rest| rest.strip_suffix(':'))
        .is_some_and(|inside| {
            !inside.is_empty()
                && inside
                    .chars()
                    .all(|character| character == ':' || is_tag_character(character))
        })
}
