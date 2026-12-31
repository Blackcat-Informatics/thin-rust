// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Labels in their matching form, and the map from them to definitions.

use alloc::string::String;
use alloc::vec::Vec;

use super::content::slice;
use super::work::step;
use crate::folds::FOLDS;

/// Spaces, tabs and line endings, the whitespace of labels.
pub(crate) const LABEL_SPACE: [char; 4] = [' ', '\t', '\n', '\r'];

/// Appends the matching form of a label without its brackets: case-folded, without
/// outer whitespace and with each inner run of it as one space.
pub(crate) fn normalize(label: &str, out: &mut String) {
    step(label.len());
    let start = out.len();
    for word in label.split(LABEL_SPACE).filter(|word| !word.is_empty()) {
        if out.len() > start {
            out.push(' ');
        }
        for c in word.chars() {
            if c.is_ascii() {
                out.push(c.to_ascii_lowercase());
            } else if let Ok(i) = FOLDS.binary_search_by_key(&c, |&(from, _)| from) {
                out.extend(FOLDS[i].1.iter().filter(|&&to| to != '\0'));
            } else {
                out.push(c);
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Link {
    Entry(usize),
    Fork(usize),
}

/// The labels below a fork agree in all bits before `bit` and differ in it.
#[derive(Debug)]
struct Fork {
    bit: usize,
    next: [Link; 2],
    /// Any entry below the fork.
    entry: usize,
}

/// The first definition of each label, found through a binary radix tree. A
/// lookup or insertion visits at most eight forks for each byte of its label,
/// however many labels there are.
#[derive(Debug, Default)]
pub(crate) struct Labels {
    /// The matching forms, one after the other.
    text: String,
    /// In the order of the document.
    entries: Vec<Entry>,
    forks: Vec<Fork>,
    root: Option<Link>,
}

/// A label and its first definition.
#[derive(Debug)]
struct Entry {
    /// The place of its matching form.
    start: usize,
    end: usize,
    definition: usize,
}

/// Bit `at` of a label that zero bytes follow.
fn bit(label: &str, at: usize) -> usize {
    let byte = label.as_bytes().get(at / 8).copied().unwrap_or(0);
    usize::from(byte >> (7 - at % 8) & 1)
}

impl Labels {
    pub(crate) fn clear(&mut self) {
        self.text.clear();
        self.entries.clear();
        self.forks.clear();
        self.root = None;
    }

    pub(crate) fn capacity_bytes(&self) -> usize {
        self.text.capacity()
            + self.entries.capacity() * size_of::<Entry>()
            + self.forks.capacity() * size_of::<Fork>()
    }

    pub(crate) const fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn known(&self, entry: usize) -> &str {
        let Entry { start, end, .. } = self.entries[entry];
        slice(&self.text, start..end)
    }

    /// The first definition of a label in its matching form.
    pub(crate) fn get(&self, label: &str) -> Option<usize> {
        let near = self.nearest(label)?;
        (self.known(near) == label).then_some(self.entries[near].definition)
    }

    /// Adds a label, unless it is present.
    pub(crate) fn insert(&mut self, label: &str, definition: usize) {
        let start = self.text.len();
        normalize(label, &mut self.text);
        let end = self.text.len();
        let new = Entry {
            start,
            end,
            definition,
        };
        let entry = self.entries.len();
        let label = slice(&self.text, start..end);
        let Some(near) = self.nearest(label) else {
            self.entries.push(new);
            self.root = Some(Link::Entry(entry));
            return;
        };
        let known = self.known(near);
        let Some(at) = difference(label, known) else {
            self.text.truncate(start);
            return;
        };
        let known_side = bit(known, at);
        // The new fork stands where the known path first passes its bit.
        let mut parent = None;
        let mut link = self.root;
        while let Some(Link::Fork(i)) = link {
            let fork = &self.forks[i];
            if fork.bit > at {
                break;
            }
            step(1);
            let side = bit(label, fork.bit);
            parent = Some((i, side));
            link = Some(fork.next[side]);
        }
        let mut next = [Link::Entry(entry); 2];
        next[known_side] = link.unwrap_or(Link::Entry(near));
        let fork = Link::Fork(self.forks.len());
        self.forks.push(Fork {
            bit: at,
            next,
            entry,
        });
        match parent {
            Some((i, side)) => self.forks[i].next[side] = fork,
            None => self.root = Some(fork),
        }
        self.entries.push(new);
    }

    /// The entry that shares the longest start with `label`.
    fn nearest(&self, label: &str) -> Option<usize> {
        let mut link = self.root?;
        loop {
            step(1);
            match link {
                Link::Entry(entry) => return Some(entry),
                Link::Fork(i) => {
                    let fork = &self.forks[i];
                    // All below agree with each other on the label's bytes
                    // and the byte after them.
                    if fork.bit >= (label.len() + 1) * 8 {
                        return Some(fork.entry);
                    }
                    link = fork.next[bit(label, fork.bit)];
                }
            }
        }
    }
}

/// The first bit in which two labels without `U+0000` differ.
fn difference(a: &str, b: &str) -> Option<usize> {
    let shared = a.bytes().zip(b.bytes()).take_while(|(a, b)| a == b).count();
    step(shared);
    if shared == a.len() && shared == b.len() {
        return None;
    }
    (shared * 8..shared * 8 + 8).find(|&at| bit(a, at) != bit(b, at))
}
