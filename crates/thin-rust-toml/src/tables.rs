// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The names that a document has defined, and the rules on defining more. A
//! reader and a writer both use this module, so both apply the same rules.
//!
//! The names of one table form a binary tree that branches where two names
//! first differ in a bit. A search visits at most nine branches for each byte of
//! the name that it looks for, whatever the other names are, so no choice of
//! names makes it slow. All parts lie in three vectors and refer to one another
//! by index, so that nothing walks them to release them.

use crate::work::count;
use alloc::collections::BTreeMap;
use alloc::vec::Vec;

/// What a name stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EntryKind {
    /// A scalar, an array value or an inline table.
    Closed,
    /// A table that a header named on the way to its last segment.
    Implicit,
    /// A table that a header defined, the root, or an open inline table.
    Header,
    /// A table that a dotted key created.
    Dotted,
    /// An array of tables. Its children are those of its last element.
    Array,
}

/// The place of a subtree.
#[derive(Debug, Clone, Copy)]
enum Link {
    Empty,
    Entry(usize),
    Branch(usize),
}

#[derive(Debug)]
struct Entry {
    /// The bounds of the name in [`Tables::names`].
    name: (usize, usize),
    kind: EntryKind,
    children: Link,
}

/// Names below a branch agree in every bit before its position.
#[derive(Debug)]
struct Branch {
    /// Nine positions for each byte: first whether the name has the byte, then
    /// its bits from the highest.
    position: u64,
    /// One entry below the branch.
    sample: usize,
    /// The names with a zero and with a one at the position.
    next: [Link; 2],
}

/// The state to restore when an inline table closes.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Mark {
    entries: usize,
    branches: usize,
    names: usize,
}

impl Mark {
    /// The table that opened at this mark.
    pub(crate) const fn table(self) -> usize {
        self.entries
    }
}

/// The first entry of a key that takes the account over its limit.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Excess {
    pub(crate) segment: usize,
    pub(crate) total: u64,
}

/// The table at the root of the document.
const ROOT: usize = 0;

#[derive(Debug)]
pub(crate) struct Tables {
    names: Vec<u8>,
    entries: Vec<Entry>,
    branches: Vec<Branch>,
    /// Slots of entries and branches that no name reaches, for reuse.
    free_entries: Vec<usize>,
    free_branches: Vec<usize>,
    /// The starts of name bytes that no name reaches, by their length.
    free_names: BTreeMap<usize, Vec<usize>>,
    /// The inline tables that are open. Storage is reused only while none is, so
    /// that [`Tables::close_inline`] never truncates a slot that is in use.
    open_inline: usize,
    /// The table of the last header.
    current: usize,
    retained: u64,
    limit: u64,
}

impl Default for Tables {
    fn default() -> Self {
        Self {
            names: Vec::new(),
            entries: Vec::new(),
            branches: Vec::new(),
            free_entries: Vec::new(),
            free_branches: Vec::new(),
            free_names: BTreeMap::new(),
            open_inline: 0,
            current: ROOT,
            retained: 0,
            limit: 0,
        }
    }
}

impl Tables {
    /// Forgets every name and sets the limit, and keeps the capacity of the vectors
    /// for the next document.
    pub(crate) fn reset(&mut self, limit: u64) {
        self.names.clear();
        self.entries.clear();
        self.branches.clear();
        self.free_entries.clear();
        self.free_branches.clear();
        self.free_names.clear();
        self.open_inline = 0;
        self.current = ROOT;
        self.retained = 0;
        self.limit = limit;
        // The root is the first entry. It never closes, so it does not count as open.
        self.entries.push(Entry {
            name: (0, 0),
            kind: EntryKind::Header,
            children: Link::Empty,
        });
    }

    /// The bytes that the vectors hold in capacity, whether or not they are in use.
    pub(crate) fn capacity_bytes(&self) -> usize {
        let free_names: usize = self
            .free_names
            .values()
            .map(|starts| starts.capacity() * core::mem::size_of::<usize>())
            .sum();
        self.names.capacity()
            + self.entries.capacity() * core::mem::size_of::<Entry>()
            + self.branches.capacity() * core::mem::size_of::<Branch>()
            + (self.free_entries.capacity() + self.free_branches.capacity())
                * core::mem::size_of::<usize>()
            + free_names
    }

    /// Gives back the capacity that no name in use needs.
    pub(crate) fn release_capacity(&mut self) {
        self.names.shrink_to_fit();
        self.entries.shrink_to_fit();
        self.branches.shrink_to_fit();
        self.free_entries.clear();
        self.free_entries.shrink_to_fit();
        self.free_branches.clear();
        self.free_branches.shrink_to_fit();
        self.free_names.clear();
    }

    /// The table of the last header, or the root before the first one.
    pub(crate) const fn current(&self) -> usize {
        self.current
    }

    /// Begin a table without a name of its own.
    pub(crate) fn open_inline(&mut self) -> Mark {
        let mark = Mark {
            entries: self.entries.len(),
            branches: self.branches.len(),
            names: self.names.len(),
        };
        self.open_inline += 1;
        self.entries.push(Entry {
            name: (mark.names, mark.names),
            kind: EntryKind::Header,
            children: Link::Empty,
        });
        mark
    }

    /// Forget the names of an inline table. Only names inside it came after its
    /// mark, and none of them can be used again.
    pub(crate) fn close_inline(&mut self, mark: Mark) {
        self.open_inline -= 1;
        self.entries.truncate(mark.entries);
        self.branches.truncate(mark.branches);
        self.names.truncate(mark.names);
    }

    /// Define the table of a header and make it the current one. A failure is
    /// the index of the segment in conflict.
    pub(crate) fn header<'n>(
        &mut self,
        names: impl ExactSizeIterator<Item = &'n str>,
        array: bool,
    ) -> Result<Option<Excess>, usize> {
        let count = names.len();
        let mut table = ROOT;
        let mut excess = None;
        for (index, name) in names.enumerate() {
            let last = index + 1 == count;
            let kind = match (last, array) {
                (false, _) => EntryKind::Implicit,
                (true, false) => EntryKind::Header,
                (true, true) => EntryKind::Array,
            };
            let (entry, created) = self.enter(table, name.as_bytes(), kind);
            if created {
                self.account(name, index, &mut excess);
            } else {
                let found = &mut self.entries[entry];
                match (last, found.kind) {
                    (false, EntryKind::Closed) => return Err(index),
                    (false, _) => {}
                    (true, EntryKind::Implicit) if !array => found.kind = EntryKind::Header,
                    (true, EntryKind::Array) if array => {
                        // The tables of the previous element can no longer be named.
                        let old = core::mem::replace(&mut found.children, Link::Empty);
                        self.release(old);
                    }
                    (true, _) => return Err(index),
                }
            }
            table = entry;
        }
        self.current = table;
        Ok(excess)
    }

    /// Define the key of a pair in `table`. A failure is the index of the
    /// segment in conflict.
    pub(crate) fn key<'n>(
        &mut self,
        mut table: usize,
        names: impl ExactSizeIterator<Item = &'n str>,
    ) -> Result<Option<Excess>, usize> {
        let count = names.len();
        let mut excess = None;
        for (index, name) in names.enumerate() {
            let last = index + 1 == count;
            let kind = if last {
                EntryKind::Closed
            } else {
                EntryKind::Dotted
            };
            let (entry, created) = self.enter(table, name.as_bytes(), kind);
            if created {
                self.account(name, index, &mut excess);
            } else if last || self.entries[entry].kind != EntryKind::Dotted {
                return Err(index);
            }
            table = entry;
        }
        Ok(excess)
    }

    fn account(&mut self, name: &str, segment: usize, excess: &mut Option<Excess>) {
        self.retained = self.retained.saturating_add(name.len() as u64 + 16);
        if self.retained > self.limit && excess.is_none() {
            *excess = Some(Excess {
                segment,
                total: self.retained,
            });
        }
    }

    /// Find `name` in `table`, or create it with `kind`. Give its entry and
    /// whether it is new.
    fn enter(&mut self, table: usize, name: &[u8], kind: EntryKind) -> (usize, bool) {
        let Some(sample) = self.nearest(table, name) else {
            let created = self.push(name, kind);
            self.entries[table].children = Link::Entry(created);
            return (created, true);
        };
        let (start, end) = self.entries[sample].name;
        let other = &self.names[start..end];
        let common = name.iter().zip(other).take_while(|(a, b)| a == b).count();
        count(common + 1);
        let start = 9 * common as u64;
        let position = match (name.get(common), other.get(common)) {
            (None, None) => return (sample, false),
            (Some(a), Some(b)) => start + 1 + u64::from((a ^ b).leading_zeros()),
            _ => start,
        };
        let created = self.push(name, kind);
        // The names below a later branch agree at the new position, so the new
        // branch belongs above that one.
        let mut parent = None;
        let mut link = self.entries[table].children;
        while let Link::Branch(index) = link
            && self.branches[index].position < position
        {
            count(1);
            let side = usize::from(bit(name, self.branches[index].position));
            parent = Some((index, side));
            link = self.branches[index].next[side];
        }
        let side = usize::from(bit(name, position));
        let mut next = [link; 2];
        next[side] = Link::Entry(created);
        let branch = Link::Branch(self.alloc_branch(Branch {
            position,
            sample: created,
            next,
        }));
        match parent {
            Some((index, side)) => self.branches[index].next[side] = branch,
            None => self.entries[table].children = branch,
        }
        (created, true)
    }

    /// Adds an entry for `name` and gives its index.
    fn push(&mut self, name: &[u8], kind: EntryKind) -> usize {
        count(name.len());
        let name = self.store(name);
        self.alloc_entry(Entry {
            name,
            kind,
            children: Link::Empty,
        })
    }

    /// Frees the entries and branches below `link`, which no name reaches any
    /// more. Each is taken from the free lists by a later allocation.
    fn release(&mut self, link: Link) {
        let mut pending = alloc::vec![link];
        while let Some(link) = pending.pop() {
            match link {
                Link::Empty => {}
                Link::Entry(index) => {
                    let entry = &self.entries[index];
                    pending.push(entry.children);
                    let (start, end) = entry.name;
                    self.free_entries.push(index);
                    if end > start {
                        self.free_names.entry(end - start).or_default().push(start);
                    }
                }
                Link::Branch(index) => {
                    let branch = &self.branches[index];
                    pending.extend(branch.next);
                    self.free_branches.push(index);
                }
            }
        }
    }

    /// The bounds of `name` in [`Tables::names`]. A freed run of the same length
    /// is reused when no inline table is open.
    fn store(&mut self, name: &[u8]) -> (usize, usize) {
        if self.open_inline == 0
            && let Some(starts) = self.free_names.get_mut(&name.len())
            && let Some(start) = starts.pop()
        {
            if starts.is_empty() {
                self.free_names.remove(&name.len());
            }
            self.names[start..start + name.len()].copy_from_slice(name);
            return (start, start + name.len());
        }
        let start = self.names.len();
        self.names.extend_from_slice(name);
        (start, self.names.len())
    }

    /// Stores `entry` in a freed slot when no inline table is open, and otherwise
    /// at the end. Gives the index.
    fn alloc_entry(&mut self, entry: Entry) -> usize {
        match self.free_entries.pop() {
            Some(index) if self.open_inline == 0 => {
                self.entries[index] = entry;
                index
            }
            popped => {
                if let Some(index) = popped {
                    self.free_entries.push(index);
                }
                self.entries.push(entry);
                self.entries.len() - 1
            }
        }
    }

    /// Stores `branch` in a freed slot when no inline table is open, and
    /// otherwise at the end. Gives the index.
    fn alloc_branch(&mut self, branch: Branch) -> usize {
        match self.free_branches.pop() {
            Some(index) if self.open_inline == 0 => {
                self.branches[index] = branch;
                index
            }
            popped => {
                if let Some(index) = popped {
                    self.free_branches.push(index);
                }
                self.branches.push(branch);
                self.branches.len() - 1
            }
        }
    }

    /// An entry of `table` that is `name` if the table has it, and otherwise
    /// shares with it every bit before the first one in which `name` differs
    /// from all entries on its way.
    fn nearest(&self, table: usize, name: &[u8]) -> Option<usize> {
        // From here on `name` has no byte, and no name below such a branch can
        // equal it.
        let end = 9 * name.len() as u64;
        let mut link = self.entries[table].children;
        loop {
            count(1);
            match link {
                Link::Empty => return None,
                Link::Entry(entry) => return Some(entry),
                Link::Branch(index) => {
                    let branch = &self.branches[index];
                    if branch.position > end {
                        return Some(branch.sample);
                    }
                    link = branch.next[usize::from(bit(name, branch.position))];
                }
            }
        }
    }
}

/// The bit of a name at a position. Past its end every bit is zero.
fn bit(name: &[u8], position: u64) -> bool {
    let byte = usize::try_from(position / 9)
        .ok()
        .and_then(|index| name.get(index));
    match (byte, position % 9) {
        (None, _) => false,
        (Some(_), 0) => true,
        (Some(byte), bit) => byte >> (8 - bit) & 1 == 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each element of a repeated array of tables replaces the names of the one before,
    /// so the storage of names and index entries stops growing after the first elements.
    #[test]
    fn a_repeated_array_of_tables_keeps_its_storage_fixed() {
        let mut tables = Tables::default();
        tables.reset(u64::MAX);
        let mut sizes = Vec::new();
        for _ in 0..200 {
            tables.header(["items"].into_iter(), true).unwrap();
            let table = tables.current();
            tables.key(table, ["alpha"].into_iter()).unwrap();
            tables.key(table, ["beta"].into_iter()).unwrap();
            sizes.push((
                tables.names.len(),
                tables.entries.len(),
                tables.branches.len(),
            ));
        }
        assert!(sizes[2..].iter().all(|size| *size == sizes[2]), "{sizes:?}");
    }
}
