// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The characters of tags.

use thin_rust_regex::unicode::CATEGORIES;

/// The general categories of a letter, a mark, a decimal or a letter number.
const NAMES: [&str; 4] = ["L", "M", "Nd", "Nl"];

fn in_name_categories(c: char) -> bool {
    let point = u32::from(c);
    CATEGORIES
        .iter()
        .filter(|(category, _)| NAMES.contains(category))
        .any(|(_, ranges)| {
            let after = ranges.partition_point(|&(_, high)| high < point);
            ranges.get(after).is_some_and(|&(low, _)| low <= point)
        })
}

/// A character of a tag.
pub(crate) fn is_tag(c: char) -> bool {
    matches!(c, '_' | '@' | '#' | '%') || in_name_categories(c)
}
