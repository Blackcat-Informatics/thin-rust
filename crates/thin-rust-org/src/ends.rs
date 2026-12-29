// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The searches for the line that closes an opener.
//!
//! A search stops before the next heading and keeps what it found, so that many
//! openers without an end read the lines after them once. The offsets that the
//! callers ask for only grow.

use alloc::vec::Vec;
use core::cmp::Ordering;
use core::ops::Range;

use crate::line::Line;

/// The nearest line of one shape.
#[derive(Default)]
pub(crate) struct NextLine {
    found: Option<usize>,
    /// Without a found line, the offset that the search reached.
    searched: usize,
}

impl NextLine {
    /// The start of the first line from `from` that `closes`, before any heading.
    pub(crate) fn find<'s>(
        &mut self,
        source: &'s str,
        from: usize,
        closes: impl Fn(&Line<'s>) -> bool,
    ) -> Option<usize> {
        match self.found {
            Some(found) if found >= from => return Some(found),
            None if from <= self.searched => return None,
            _ => {}
        }
        let mut at = from;
        self.found = None;
        while at < source.len() {
            let line = Line::at(source, at);
            if line.heading().is_some() {
                break;
            }
            if closes(&line) {
                self.found = Some(at);
                break;
            }
            at = line.end;
        }
        self.searched = at;
        self.found
    }
}

/// One end line of a block.
struct End {
    name: Range<usize>,
    start: usize,
}

/// The end lines of blocks up to the next heading, in the order of their names in
/// ASCII lowercase and then of their offsets.
#[derive(Default)]
pub(crate) struct BlockEnds {
    ends: Vec<End>,
    searched: usize,
}

impl BlockEnds {
    /// The start of the first end line of the block `name` from `from`.
    pub(crate) fn find(&mut self, source: &str, from: usize, name: &str) -> Option<usize> {
        if from > self.searched {
            self.collect(source, from);
        }
        let at = self.ends.partition_point(|end| {
            compare(named(source, end), name)
                .then(end.start.cmp(&from))
                .is_lt()
        });
        let end = self.ends.get(at)?;
        named(source, end)
            .eq_ignore_ascii_case(name)
            .then_some(end.start)
    }

    fn collect(&mut self, source: &str, from: usize) {
        self.ends.clear();
        let mut at = from;
        while at < source.len() {
            let line = Line::at(source, at);
            if line.heading().is_some() {
                break;
            }
            if let Some(name) = line.block_end() {
                self.ends.push(End { name, start: at });
            }
            at = line.end;
        }
        self.searched = at;
        self.ends.sort_unstable_by(|a, b| {
            compare(named(source, a), named(source, b)).then(a.start.cmp(&b.start))
        });
    }
}

fn named<'s>(source: &'s str, end: &End) -> &'s str {
    source.get(end.name.clone()).unwrap_or_default()
}

/// The order of two names in ASCII lowercase. It reads no further than the
/// shorter name.
fn compare(a: &str, b: &str) -> Ordering {
    #[cfg(test)]
    crate::work::visited(a.len().min(b.len()) + 1);
    a.bytes()
        .map(|b| b.to_ascii_lowercase())
        .cmp(b.bytes().map(|b| b.to_ascii_lowercase()))
}
