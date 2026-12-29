// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The searches for the line that closes an opener.
//!
//! A search stops before the next heading and keeps what it found, so that many
//! openers without an end read the lines after them once. The offsets that the
//! callers ask for only grow.

use alloc::vec::Vec;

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

const NONE: usize = usize::MAX;

/// One byte of a block name in a tree of the names.
struct Node {
    byte: u8,
    child: usize,
    sibling: usize,
    /// The first and the last end line of the name that ends here.
    first: usize,
    last: usize,
}

/// One end line of a block.
struct End {
    start: usize,
    next: usize,
}

/// The end lines of blocks up to the next heading, by their names in any ASCII
/// letter case.
#[derive(Default)]
pub(crate) struct BlockEnds {
    nodes: Vec<Node>,
    ends: Vec<End>,
    searched: usize,
}

impl BlockEnds {
    /// The start of the first end line of the block `name` from `from`.
    pub(crate) fn find(&mut self, source: &str, from: usize, name: &str) -> Option<usize> {
        if from > self.searched {
            self.collect(source, from);
        }
        let mut node = 0;
        for byte in name.bytes() {
            node = self.child(node, byte.to_ascii_lowercase())?;
        }
        let node = self.nodes.get_mut(node)?;
        while let Some(end) = self.ends.get(node.first) {
            if end.start >= from {
                return Some(end.start);
            }
            #[cfg(test)]
            crate::work::visited(1);
            node.first = end.next;
        }
        None
    }

    fn child(&self, parent: usize, byte: u8) -> Option<usize> {
        let mut at = self.nodes.get(parent)?.child;
        while let Some(node) = self.nodes.get(at) {
            #[cfg(test)]
            crate::work::visited(1);
            if node.byte == byte {
                return Some(at);
            }
            at = node.sibling;
        }
        None
    }

    fn collect(&mut self, source: &str, from: usize) {
        self.nodes.clear();
        self.ends.clear();
        self.push_node(0, NONE);
        let mut at = from;
        while at < source.len() {
            let line = Line::at(source, at);
            if line.heading().is_some() {
                break;
            }
            if let Some(name) = line.block_end() {
                self.insert(line.text(name), at);
            }
            at = line.end;
        }
        self.searched = at;
    }

    fn push_node(&mut self, byte: u8, sibling: usize) -> usize {
        self.nodes.push(Node {
            byte,
            child: NONE,
            sibling,
            first: NONE,
            last: NONE,
        });
        self.nodes.len() - 1
    }

    fn insert(&mut self, name: &str, start: usize) {
        let mut node = 0;
        for byte in name.bytes().map(|b| b.to_ascii_lowercase()) {
            node = if let Some(child) = self.child(node, byte) {
                child
            } else {
                let sibling = self.nodes.get(node).map_or(NONE, |n| n.child);
                let child = self.push_node(byte, sibling);
                if let Some(parent) = self.nodes.get_mut(node) {
                    parent.child = child;
                }
                child
            };
        }
        let added = self.ends.len();
        self.ends.push(End { start, next: NONE });
        if let Some(node) = self.nodes.get_mut(node) {
            match self.ends.get_mut(node.last) {
                Some(last) => last.next = added,
                None => node.first = added,
            }
            node.last = added;
        }
    }
}
