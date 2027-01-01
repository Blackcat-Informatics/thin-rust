// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! A list that grows in blocks. Once the first block is full, growth copies no entry.

use alloc::vec::Vec;
use core::ops::{Index, IndexMut};

/// The entries of each block but the last.
const BLOCK: usize = 1024;

/// A list of `T` in blocks of [`BLOCK`]. It has room for less than one block beyond its
/// entries, apart from the list of the blocks.
#[derive(Debug)]
pub(crate) struct Blocks<T> {
    /// All are full but the last one.
    blocks: Vec<Vec<T>>,
    len: usize,
}

impl<T> Blocks<T> {
    /// An empty list, with room for `count` entries or for one block if that is less.
    pub(crate) fn with_capacity(count: usize) -> Self {
        Self {
            blocks: alloc::vec![Vec::with_capacity(count.min(BLOCK))],
            len: 0,
        }
    }

    pub(crate) const fn len(&self) -> usize {
        self.len
    }

    pub(crate) fn push(&mut self, entry: T) {
        match self.blocks.last_mut() {
            Some(last) if last.len() < BLOCK => {
                if last.len() == last.capacity() {
                    // The first block can be small. It doubles as a vector does, and not
                    // beyond its size.
                    let size = (2 * last.len()).clamp(4, BLOCK);
                    last.reserve_exact(size - last.len());
                }
                last.push(entry);
            }
            _ => {
                let mut block = Vec::with_capacity(BLOCK);
                block.push(entry);
                self.blocks.push(block);
            }
        }
        self.len += 1;
    }

    pub(crate) fn get(&self, at: usize) -> Option<&T> {
        self.blocks.get(at / BLOCK)?.get(at % BLOCK)
    }
}

impl<T> Index<usize> for Blocks<T> {
    type Output = T;

    fn index(&self, at: usize) -> &T {
        &self.blocks[at / BLOCK][at % BLOCK]
    }
}

impl<T> IndexMut<usize> for Blocks<T> {
    fn index_mut(&mut self, at: usize) -> &mut T {
        &mut self.blocks[at / BLOCK][at % BLOCK]
    }
}

#[cfg(test)]
mod tests {
    use super::{BLOCK, Blocks};

    #[test]
    fn entries_keep_their_places_and_the_room_stays_within_a_block() {
        for start in [0, 1, 3, BLOCK - 1, BLOCK, 5 * BLOCK] {
            let mut list = Blocks::with_capacity(start);
            for at in 0..=3 * BLOCK {
                assert_eq!((list.len(), list.get(at)), (at, None));
                list.push(at);
                let room: usize = list.blocks.iter().map(alloc::vec::Vec::capacity).sum();
                assert!(
                    room - list.len() < BLOCK.max(start.min(BLOCK) + 1),
                    "{start} {at}"
                );
            }
            list[BLOCK] = 7;
            assert_eq!((list[BLOCK - 1], list[BLOCK]), (BLOCK - 1, 7));
            assert_eq!(list[3 * BLOCK], 3 * BLOCK);
            assert_eq!(list.get(usize::MAX), None);
        }
    }
}
