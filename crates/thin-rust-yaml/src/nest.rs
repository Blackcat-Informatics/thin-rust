// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The open collections, one byte for each.

use alloc::{collections::TryReserveError, vec::Vec};

/// The collection is a mapping.
pub(crate) const MAPPING: u8 = 1;
/// The collection is in flow layout.
pub(crate) const FLOW: u8 = 1 << 1;
/// An entry has begun.
pub(crate) const FILLED: u8 = 1 << 2;
/// The next node is the value of a mapping entry.
pub(crate) const VALUE: u8 = 1 << 3;
/// The current entry of a block mapping began with `?`.
pub(crate) const EXPLICIT: u8 = 1 << 4;
/// The entries stand one indentation step to the right of those of the parent.
pub(crate) const INDENTED: u8 = 1 << 5;
/// The first entry stands on the line that is already open.
pub(crate) const COMPACT: u8 = 1 << 6;

const WORD: usize = size_of::<u128>();

/// A stack of bytes. The top is apart, and the word holds the ones below it, the
/// zero of the empty stack among them. Each 16 more take one word of heap storage.
#[derive(Debug, Default)]
pub(crate) struct Nest {
    /// The innermost collection, or zero if none is open.
    pub(crate) top: u8,
    len: usize,
    word: u128,
    spill: Vec<u128>,
}

impl Nest {
    pub(crate) const fn len(&self) -> usize {
        self.len
    }

    /// Open a collection. The stack is unchanged if the allocator refuses.
    pub(crate) fn push(&mut self, level: u8) -> Result<(), TryReserveError> {
        if self.len > 0 && self.len.is_multiple_of(WORD) {
            self.spill.try_reserve(1)?;
            self.spill.push(self.word);
            self.word = 0;
        }
        self.word = (self.word << 8) | u128::from(self.top);
        self.top = level;
        self.len += 1;
        Ok(())
    }

    /// Close the innermost collection. The caller has checked that one is open.
    pub(crate) fn pop(&mut self) {
        [self.top, ..] = self.word.to_le_bytes();
        self.word >>= 8;
        self.len -= 1;
        if self.len > 0
            && self.len.is_multiple_of(WORD)
            && let Some(word) = self.spill.pop()
        {
            self.word = word;
        }
    }

    pub(crate) fn clear(&mut self) {
        self.top = 0;
        self.len = 0;
        self.word = 0;
        self.spill.clear();
    }

    pub(crate) fn heap_bytes(&self) -> usize {
        self.spill.capacity() * WORD
    }
}
