// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Prefix codes: decode tables built from code lengths, and length-limited
//! code construction for the encoder.
//!
//! Codes are assigned from lengths as RFC 1951 §3.2.2 describes: shorter codes
//! first, and within one length in symbol order. The stream carries each code
//! most-significant bit first while every other field is least-significant bit
//! first, so a code is bit-reversed once here and both the decoder's table
//! index and the encoder's bit writer can then work LSB-first.

use alloc::vec::Vec;

use crate::error::{Alphabet, ErrorKind};

// RFC 1951's largest alphabet includes 288 literal/length symbols (two
// reserved). Encoder alphabets are smaller, but share this bounded workspace.
const MAX_SYMBOLS: usize = 288;
const MAX_NODES: usize = 2 * MAX_SYMBOLS - 1;

// --- Decode-table entries -------------------------------------------------
//
// bits 0–7   bits consumed
// bits 8–11  tag
// bits 12–15 extra-bit count (length / distance), subtable index width (link),
//            or the first literal's code length (pair)
// bits 16–31 value

pub(crate) const TAG_LITERAL: u32 = 0;
pub(crate) const TAG_PAIR: u32 = 1;
pub(crate) const TAG_LENGTH: u32 = 2;
pub(crate) const TAG_END: u32 = 3;
pub(crate) const TAG_LINK: u32 = 4;
pub(crate) const TAG_INVALID: u32 = 5;
pub(crate) const TAG_BAD_SYMBOL: u32 = 6;
pub(crate) const TAG_DISTANCE: u32 = 7;

#[inline]
pub(crate) const fn entry(bits: u32, tag: u32, aux: u32, value: u32) -> u32 {
    bits | (tag << 8) | (aux << 12) | (value << 16)
}
#[inline]
pub(crate) const fn entry_bits(e: u32) -> u32 {
    e & 0xFF
}
#[inline]
pub(crate) const fn entry_tag(e: u32) -> u32 {
    (e >> 8) & 0xF
}
#[inline]
pub(crate) const fn entry_aux(e: u32) -> u32 {
    (e >> 12) & 0xF
}
#[inline]
pub(crate) const fn entry_value(e: u32) -> u32 {
    e >> 16
}

/// What a symbol of the alphabet means once decoded.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Kind {
    /// Code-length symbols 0–18: the value is the symbol.
    CodeLength,
    /// Literal/length symbols 0–287.
    LiteralLength,
    /// Distance symbols 0–31.
    Distance,
}

impl Kind {
    const fn alphabet(self) -> Alphabet {
        match self {
            Self::CodeLength => Alphabet::CodeLength,
            Self::LiteralLength => Alphabet::LiteralLength,
            Self::Distance => Alphabet::Distance,
        }
    }

    /// The entry a decoded `symbol` of `bits` code bits becomes.
    fn symbol_entry(self, symbol: usize, bits: u32) -> u32 {
        match self {
            Self::CodeLength => entry(bits, TAG_LITERAL, 0, symbol as u32),
            Self::LiteralLength => match symbol {
                0..=255 => entry(bits, TAG_LITERAL, 0, symbol as u32),
                256 => entry(bits, TAG_END, 0, 0),
                257..=285 => {
                    let index = symbol - 257;
                    entry(
                        bits,
                        TAG_LENGTH,
                        u32::from(crate::tables::LENGTH_EXTRA[index]),
                        u32::from(crate::tables::LENGTH_BASE[index]),
                    )
                }
                _ => entry(bits, TAG_BAD_SYMBOL, 0, symbol as u32),
            },
            Self::Distance => match symbol {
                0..=29 => entry(
                    bits,
                    TAG_DISTANCE,
                    u32::from(crate::tables::DIST_EXTRA[symbol]),
                    u32::from(crate::tables::DIST_BASE[symbol]),
                ),
                _ => entry(bits, TAG_BAD_SYMBOL, 0, symbol as u32),
            },
        }
    }
}

/// Reverse the low `len` bits of `code`.
#[inline]
pub(crate) const fn reverse_bits(code: u32, len: u32) -> u32 {
    code.reverse_bits() >> (32 - len)
}

/// How many codes each length has. The entry for the length 0 is 0.
fn count_lengths(lengths: &[u8], kind: Kind) -> Result<[usize; 16], ErrorKind> {
    let mut count = [0; 16];
    for &len in lengths {
        count[usize::from(len)] += 1;
    }
    count[0] = 0;
    // Kraft check: over-subscription means no prefix code has these lengths.
    let mut left = 1;
    for &codes in &count[1..] {
        left *= 2;
        if codes > left {
            return Err(ErrorKind::OversubscribedCode {
                alphabet: kind.alphabet(),
            });
        }
        left -= codes;
    }
    Ok(count)
}

/// A two-level decode table: a primary table indexed by the next
/// `primary_bits` stream bits, and subtables for longer codes.
///
/// The primary table is no wider than the longest code, so a code of a few
/// short lengths costs a few entries to build, and none is ever cleared
/// beforehand.
#[derive(Clone, Debug)]
pub(crate) struct DecodeTable {
    pub(crate) entries: Vec<u32>,
    pub(crate) primary_bits: u32,
    /// The primary width for codes that are at least as long.
    max_bits: u32,
    /// Entries written by every build, for the test of the work bound.
    #[cfg(test)]
    pub(crate) written: usize,
}

impl DecodeTable {
    /// The entries of the largest table for an alphabet: the primary table and
    /// every subtable.
    ///
    /// Codes are placed in ascending order without gaps, so a subtable is full
    /// unless it is the last. Of those `w` bits wide only the first can hold a
    /// code shorter than the widest, so every other full one has a symbol for
    /// each entry. That leaves the first of each width and the last.
    pub(crate) const fn max_entries(max_bits: u32, longest: u32, symbols: usize) -> usize {
        let widest = longest - max_bits;
        let subtables = if widest == 0 {
            0
        } else {
            symbols + (3 << widest)
        };
        (1 << max_bits) + subtables
    }

    pub(crate) const fn new(max_bits: u32) -> Self {
        Self {
            entries: Vec::new(),
            primary_bits: 0,
            max_bits,
            #[cfg(test)]
            written: 0,
        }
    }

    #[inline]
    pub(crate) const fn primary_mask(&self) -> u64 {
        (1 << self.primary_bits) - 1
    }

    /// Build the table for `lengths` (index = symbol), in a vector that takes
    /// `room` entries when it is first used.
    ///
    /// The primary table begins as one entry and doubles for each code length,
    /// so that a code is written once and copied with everything shorter.
    pub(crate) fn build(
        &mut self,
        lengths: &[u8],
        kind: Kind,
        room: usize,
    ) -> Result<(), ErrorKind> {
        let count = count_lengths(lengths, kind)?;
        // The symbols in the order of their codes: by length, then by symbol.
        let mut start = [0; 16];
        for len in 1..16 {
            start[len] = start[len - 1] + count[len - 1];
        }
        let mut order = [0_u16; MAX_SYMBOLS];
        for (symbol, &len) in lengths.iter().enumerate() {
            if len != 0 {
                let at = &mut start[usize::from(len)];
                order[*at] = symbol as u16;
                *at += 1;
            }
        }
        let mut symbols = order.iter().map(|&symbol| usize::from(symbol));

        let longest = count.iter().rposition(|&codes| codes != 0).unwrap_or(0) as u32;
        let primary = longest.clamp(1, self.max_bits);
        self.primary_bits = primary;
        self.entries.clear();
        self.entries.reserve_exact(room);
        self.entries.push(entry(primary, TAG_INVALID, 0, 0));
        let mut code = 0;
        for len in 1..=primary {
            code <<= 1;
            self.entries.extend_from_within(..);
            for symbol in symbols.by_ref().take(count[len as usize]) {
                let index = reverse_bits(code, len) as usize;
                self.entries[index] = kind.symbol_entry(symbol, len);
                code += 1;
            }
            #[cfg(test)]
            {
                self.written += self.entries.len() / 2 + count[len as usize];
            }
        }

        // The subtable that takes the next code.
        let mut offset = 0;
        for len in primary + 1..=longest {
            code <<= 1;
            let own = len - primary;
            for placed in 0..count[len as usize] {
                let Some(symbol) = symbols.next() else {
                    break;
                };
                let index = reverse_bits(code, len);
                let prefix = (index & ((1 << primary) - 1)) as usize;
                if entry_tag(self.entries[prefix]) != TAG_LINK {
                    // The first code under this prefix: the codes that follow
                    // fill the subtable, and the longest of them sets its width.
                    let mut width = own;
                    let mut left = (1_usize << own).saturating_sub(count[len as usize] - placed);
                    while left > 0 && primary + width < longest {
                        width += 1;
                        left = (2 * left).saturating_sub(count[(primary + width) as usize]);
                    }
                    offset = self.entries.len();
                    self.entries[prefix] = entry(primary, TAG_LINK, width, offset as u32);
                    let invalid = entry(primary + width, TAG_INVALID, 0, 0);
                    self.entries.resize(offset + (1 << width), invalid);
                    #[cfg(test)]
                    {
                        self.written += 1 << width;
                    }
                }
                let meaning = kind.symbol_entry(symbol, len);
                let slots = &mut self.entries[offset + (index >> primary) as usize..];
                for slot in slots.iter_mut().step_by(1 << own) {
                    *slot = meaning;
                    #[cfg(test)]
                    {
                        self.written += 1;
                    }
                }
                code += 1;
            }
        }
        Ok(())
    }

    /// Replace each primary literal entry whose remaining index bits hold a
    /// whole second literal code with a two-literal entry. The primary table
    /// first grows to its full width, where more pairs fit.
    pub(crate) fn pair_literals(&mut self) {
        let shortest = self.entries[..1 << self.primary_bits]
            .iter()
            .filter(|&&e| entry_tag(e) == TAG_LITERAL)
            .map(|&e| entry_bits(e))
            .min();
        if shortest.is_none_or(|bits| 2 * bits > self.max_bits) {
            return;
        }
        // A table below its full width has no subtables behind it.
        while self.primary_bits < self.max_bits {
            self.entries.extend_from_within(..);
            self.primary_bits += 1;
        }
        // The second literal stands at a lower index, which is not yet changed.
        for index in (0..1_usize << self.primary_bits).rev() {
            let first = self.entries[index];
            if entry_tag(first) != TAG_LITERAL {
                continue;
            }
            let l1 = entry_bits(first);
            let second = self.entries[index >> l1];
            let l2 = entry_bits(second);
            if entry_tag(second) != TAG_LITERAL || l1 + l2 > self.primary_bits {
                continue;
            }
            let value = entry_value(first) | (entry_value(second) << 8);
            self.entries[index] = entry(l1 + l2, TAG_PAIR, l1, value);
        }
    }
}

// --- Encoder-side construction --------------------------------------------

/// Huffman code lengths for `freqs`, limited to `limit` bits.
///
/// The two-queue tree minimizes the unconstrained weighted length. If that
/// tree exceeds `limit`, the bounded repair below enforces the length bound
/// while preserving the prefix-code constraint.
///
/// Symbols with a zero count get length 0. When fewer than two symbols are
/// used, two one-bit codes are assigned (the used symbol, if any, and the
/// lowest other symbol) so the emitted code is always complete.
pub(crate) fn code_lengths(freqs: &[u32], limit: u8, lengths: &mut [u8]) {
    debug_assert_eq!(freqs.len(), lengths.len());
    lengths.fill(0);
    assert!(freqs.len() <= MAX_SYMBOLS, "DEFLATE alphabet bound");
    let mut leaf_storage = [(0u32, 0u16); MAX_SYMBOLS];
    let mut used = 0;
    for (symbol, &frequency) in freqs.iter().enumerate() {
        if frequency > 0 {
            leaf_storage[used] = (frequency, symbol as u16);
            used += 1;
        }
    }
    let leaves = &mut leaf_storage[..used];
    if leaves.len() < 2 {
        let used = leaves.first().map(|&(_, s)| usize::from(s));
        let used = used.unwrap_or(1);
        lengths[used] = 1;
        lengths[usize::from(used == 0)] = 1;
        return;
    }
    leaves.sort_unstable();
    let n = leaves.len();

    // Two-queue merge: leaves in ascending order, internal nodes in creation
    // order (their weights never decrease). Ties take the leaf.
    let mut weight = [0u64; MAX_NODES];
    for (slot, &(frequency, _)) in weight.iter_mut().zip(leaves.iter()) {
        *slot = u64::from(frequency);
    }
    let mut parent = [0u16; MAX_NODES];
    let (mut leaf, mut node) = (0usize, n);
    // The lighter of the next leaf and the next unmerged internal node; ties
    // take the leaf.
    let take = |weight: &[u64], leaf: &mut usize, node: &mut usize, built: usize| {
        if *leaf < n && (*node >= built || weight[*leaf] <= weight[*node]) {
            *leaf += 1;
            *leaf - 1
        } else {
            *node += 1;
            *node - 1
        }
    };
    for built in n..(2 * n - 1) {
        let a = take(&weight, &mut leaf, &mut node, built);
        let b = take(&weight, &mut leaf, &mut node, built);
        weight[built] = weight[a] + weight[b];
        parent[a] = built as u16;
        parent[b] = built as u16;
    }
    // Depths, root first.
    let root = 2 * n - 2;
    let mut depth = [0u8; MAX_NODES];
    for index in (0..root).rev() {
        depth[index] = depth[parent[index] as usize] + 1;
    }

    let len = &mut depth[..n];
    limit_lengths(len, limit);
    for (i, &(_, symbol)) in leaves.iter().enumerate() {
        lengths[usize::from(symbol)] = len[i];
    }
}

/// Bring `len` (leaves in ascending-frequency order) within `limit` bits
/// while keeping a valid prefix code, then spend any freed code space on the
/// most frequent leaves.
fn limit_lengths(len: &mut [u8], limit: u8) {
    let cap: u64 = 1 << limit;
    let kraft = |len: &[u8]| -> u64 { len.iter().map(|&l| 1u64 << (limit - l.min(limit))).sum() };
    if len.iter().all(|&l| l <= limit) {
        return;
    }
    for l in len.iter_mut() {
        *l = (*l).min(limit);
    }
    let mut sum = kraft(len);
    while sum > cap {
        // Lengthen the least frequent leaf among the deepest that can still grow.
        // There is one: lengths that are all `limit` fit the code space.
        let mut deepest: Option<&mut u8> = None;
        for l in len.iter_mut().filter(|l| **l < limit) {
            if deepest.as_ref().is_none_or(|found| **found < *l) {
                deepest = Some(l);
            }
        }
        let Some(l) = deepest else {
            unreachable!("lengths that are all at the limit fit the code space")
        };
        *l += 1;
        sum -= 1u64 << (limit - *l);
    }
    // Shorten the most frequent leaves while the code stays a prefix code.
    let mut changed = true;
    while changed {
        changed = false;
        for i in (0..len.len()).rev() {
            if len[i] > 1 {
                let gain = 1u64 << (limit - len[i]);
                if sum + gain <= cap {
                    len[i] -= 1;
                    sum += gain;
                    changed = true;
                }
            }
        }
    }
}

/// Bit-reversed canonical codes for `lengths`, ready for an LSB-first writer.
pub(crate) fn canonical_codes(lengths: &[u8], codes: &mut [u16]) {
    let mut count = [0u32; 16];
    for &len in lengths {
        count[usize::from(len)] += 1;
    }
    count[0] = 0;
    let mut next = [0u32; 16];
    let mut code = 0u32;
    for len in 1..16 {
        code = (code + count[len - 1]) << 1;
        next[len] = code;
    }
    for (symbol, &len) in lengths.iter().enumerate() {
        if len == 0 {
            codes[symbol] = 0;
            continue;
        }
        let c = next[usize::from(len)];
        next[usize::from(len)] += 1;
        codes[symbol] = reverse_bits(c, u32::from(len)) as u16;
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec;

    use super::{
        Alphabet, DecodeTable, ErrorKind, Kind, TAG_LINK, canonical_codes, code_lengths, entry_aux,
        entry_tag, entry_value,
    };

    fn kraft_ok(lengths: &[u8], limit: u8) -> bool {
        let sum: u64 = lengths
            .iter()
            .filter(|&&l| l > 0)
            .map(|&l| 1u64 << (limit - l))
            .sum();
        sum <= 1 << limit && lengths.iter().all(|&l| l <= limit)
    }

    #[test]
    fn skewed_frequencies_are_limited_to_fifteen_bits() {
        // Fibonacci counts force an unlimited depth of about 30.
        let mut freqs = [0u32; 40];
        let (mut a, mut b) = (1u32, 1u32);
        for f in &mut freqs {
            *f = a;
            let c = a.saturating_add(b);
            a = b;
            b = c;
        }
        let mut lengths = [0u8; 40];
        code_lengths(&freqs, 15, &mut lengths);
        assert!(kraft_ok(&lengths, 15));
        assert!(lengths.iter().all(|&l| l > 0));
        let mut small = [0u8; 19];
        code_lengths(&freqs[..19], 7, &mut small);
        assert!(kraft_ok(&small, 7));
    }

    #[test]
    fn one_used_symbol_still_gets_a_complete_code() {
        let mut lengths = [0u8; 30];
        let mut freqs = [0u32; 30];
        freqs[7] = 9;
        code_lengths(&freqs, 15, &mut lengths);
        assert_eq!(lengths[7], 1);
        assert_eq!(
            lengths.iter().map(|&l| usize::from(l == 1)).sum::<usize>(),
            2
        );
        let mut none = [0u8; 30];
        code_lengths(&[0; 30], 15, &mut none);
        assert_eq!(none.iter().map(|&l| usize::from(l == 1)).sum::<usize>(), 2);
    }

    #[test]
    fn oversubscribed_lengths_are_refused_and_incomplete_accepted() {
        let mut table = DecodeTable::new(7);
        assert_eq!(
            table.build(&[1, 1, 1], Kind::CodeLength, 128),
            Err(ErrorKind::OversubscribedCode {
                alphabet: Alphabet::CodeLength
            })
        );
        assert!(table.build(&[1, 1], Kind::CodeLength, 128).is_ok());
        assert!(table.build(&[1, 0, 0], Kind::CodeLength, 128).is_ok());
    }

    /// Every code of random sets of lengths, complete or not, leads to its
    /// symbol, and no table passes the bound on its entries.
    #[test]
    fn every_code_is_found_in_a_table_within_its_bound() {
        let mut state = 0x7E57_u64;
        let mut below = |bound: usize| {
            state = state.wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(1);
            (state >> 33) as usize % bound
        };
        let (mut largest, mut checked) = ([0; 2], 0);
        for round in 0..6000 {
            let (which, max_bits, symbols, kind) = if round % 2 == 0 {
                (0, 11, 288, Kind::LiteralLength)
            } else {
                (1, 8, 32, Kind::Distance)
            };
            // Mostly long codes, and only as many as the code space has room for.
            let least = 1 + below(15);
            let mut lengths = vec![0; symbols];
            let mut space = 1 << 15;
            for _ in 0..below(2 * symbols) {
                let len = (least + below(16 - least)) as u8;
                let at = below(symbols);
                if lengths[at] == 0 && space >= 1 << (15 - len) {
                    space -= 1 << (15 - len);
                    lengths[at] = len;
                }
            }
            let room = DecodeTable::max_entries(max_bits, 15, symbols);
            let mut table = DecodeTable::new(max_bits);
            assert!(table.build(&lengths, kind, room).is_ok());
            assert!(table.entries.len() <= room, "{lengths:?}");
            largest[which] = table.entries.len().max(largest[which]);
            let mut codes = vec![0; symbols];
            canonical_codes(&lengths, &mut codes);
            for (symbol, (&code, &len)) in codes.iter().zip(&lengths).enumerate() {
                if len == 0 {
                    continue;
                }
                let bits = usize::from(code);
                let mut found = table.entries[bits & table.primary_mask() as usize];
                if entry_tag(found) == TAG_LINK {
                    let index = (bits >> max_bits) & ((1 << entry_aux(found)) - 1);
                    found = table.entries[entry_value(found) as usize + index];
                }
                assert_eq!(found, kind.symbol_entry(symbol, u32::from(len)));
                checked += 1;
            }
        }
        assert!(checked > 100_000 && largest[0] > 2048 && largest[1] > 256);
    }
}
