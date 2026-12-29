// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Block quote and list item markers, and list tightness.

use super::content::slice;
use super::lines::Cursor;
use super::tree::{ListType, NodeId, NodeKind, Tree};
use super::work::step;

/// Consumes a block quote marker with its optional column of space.
pub(crate) fn quote_marker(cursor: &mut Cursor<'_>) -> bool {
    if cursor.indent() > 3 || !cursor.after_indent().starts_with('>') {
        return false;
    }
    cursor.skip_marker(1);
    cursor.skip_columns(1);
    true
}

pub(crate) struct ItemStart {
    pub(crate) list_type: ListType,
    /// Columns that later lines of the item must be indented by.
    pub(crate) offset: usize,
    /// Nothing follows the marker on its line.
    pub(crate) blank: bool,
}

/// Recognizes a list marker; returns the item and the cursor after it.
pub(crate) fn list_marker<'a>(cursor: &Cursor<'a>) -> Option<(ItemStart, Cursor<'a>)> {
    let text = cursor.after_indent();
    let bytes = text.as_bytes();
    let (list_type, width) = match bytes.first()? {
        &b @ (b'-' | b'+' | b'*') => (ListType::Bullet { marker: b.into() }, 1),
        b'0'..=b'9' => {
            let digits = bytes
                .iter()
                .take(10)
                .take_while(|b| b.is_ascii_digit())
                .count();
            let delimiter = *bytes.get(digits)?;
            if digits > 9 || !matches!(delimiter, b'.' | b')') {
                return None;
            }
            let start = slice(text, 0..digits).parse().ok()?;
            let list_type = ListType::Ordered {
                delimiter: delimiter.into(),
                start,
            };
            (list_type, digits + 1)
        }
        _ => return None,
    };
    if !matches!(bytes.get(width), None | Some(b' ' | b'\t')) {
        return None;
    }
    let mut after = *cursor;
    after.skip_marker(width);
    let blank = after.is_blank();
    // Rules 2 and 3 take one column; rule 1 takes all of them.
    let spaces = if blank || after.indent() > 4 {
        1
    } else {
        after.indent()
    };
    after.skip_columns(spaces);
    let item = ItemStart {
        list_type,
        offset: cursor.indent() + width + spaces,
        blank,
    };
    Some((item, after))
}

/// Sets the tightness of a list whose items are all closed.
pub(crate) fn finish_list(tree: &mut Tree, list: NodeId) {
    let items = &tree.nodes[list].children;
    step(items.len());
    let separated = items
        .windows(2)
        .any(|pair| tree.first_line(pair[1]) > tree.last_line(pair[0]) + 1);
    let loose = separated || items.iter().any(|&item| has_inner_gap(tree, item));
    if let NodeKind::List { tight, .. } = &mut tree.nodes[list].kind {
        *tight = !loose;
    }
}

/// Whether a blank line lies between two block-level children of an item.
/// Definitions are no block-level elements.
fn has_inner_gap(tree: &Tree, item: NodeId) -> bool {
    step(tree.nodes[item].children.len());
    let mut previous = None;
    let mut block_seen = false;
    let mut gap = false;
    for &child in &tree.nodes[item].children {
        if previous.is_some_and(|p| tree.first_line(child) > tree.last_line(p) + 1) {
            gap = true;
        }
        previous = Some(child);
        if !matches!(tree.nodes[child].kind, NodeKind::Definition { .. }) {
            if block_seen && gap {
                return true;
            }
            block_seen = true;
            gap = false;
        }
    }
    false
}
