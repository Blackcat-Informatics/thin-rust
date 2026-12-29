// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Bracket pairing. Which brackets form links does not depend on emphasis, so
//! it is settled first.

use alloc::vec::Vec;

use super::{Found, Item};

/// A bracket pair that forms a link or image.
pub(crate) struct Link<T> {
    pub(crate) open: usize,
    pub(crate) close: usize,
    /// The first item after the link syntax.
    pub(crate) end: usize,
    pub(crate) image: bool,
    pub(crate) target: T,
}

pub(crate) struct Brackets<T> {
    /// Ordered by `close`.
    pub(crate) links: Vec<Link<T>>,
    pub(crate) literal_opens: Vec<usize>,
}

pub(crate) fn pair<T>(
    items: &[Item],
    mut target: impl FnMut(usize) -> Option<Found<T>>,
) -> Brackets<T> {
    let mut open: Vec<(usize, bool)> = Vec::new();
    let mut links = Vec::new();
    let mut literal_opens = Vec::new();
    // A `[` before this index would contain a link, so it cannot form one.
    let mut inactive_below = 0;
    let mut next = 0;

    while let Some(item) = items.get(next) {
        let index = next;
        next += 1;
        match *item {
            Item::Open { image } => open.push((index, image)),
            Item::Close => {
                let Some((opener, image)) = open.pop() else {
                    continue;
                };
                let active = image || opener >= inactive_below;
                let found = if active { target(index) } else { None };
                let Some(found) = found else {
                    literal_opens.push(opener);
                    continue;
                };
                next = next.saturating_add(found.skip).min(items.len());
                if !image {
                    inactive_below = inactive_below.max(opener);
                }
                links.push(Link {
                    open: opener,
                    close: index,
                    end: next,
                    image,
                    target: found.target,
                });
            }
            Item::Text | Item::Run { .. } => {}
        }
    }

    literal_opens.extend(open.into_iter().map(|(index, _)| index));
    literal_opens.sort_unstable();
    Brackets {
        links,
        literal_opens,
    }
}
