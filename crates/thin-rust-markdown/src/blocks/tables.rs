// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Rows of pipe tables.

use alloc::vec::Vec;
use core::ops::Range;

use super::work::step;
use crate::Alignment;

/// The cells of the row at `row`, as trimmed source ranges in which `\|` does
/// not separate. Outer pipes are optional.
pub(crate) fn cells(source: &str, row: Range<usize>) -> impl Iterator<Item = Range<usize>> + '_ {
    let bytes = source.as_bytes();
    let row = trim(bytes, row);
    let mut at = row.start;
    if !row.is_empty() && bytes[at] == b'|' {
        at += 1;
    }
    core::iter::from_fn(move || {
        if at == row.end {
            return None;
        }
        let start = at;
        while at < row.end && (bytes[at] != b'|' || (at > start && bytes[at - 1] == b'\\')) {
            at += 1;
        }
        step(at - start + 1);
        let cell = trim(bytes, start..at);
        // A pipe at the end of the row closes the last cell.
        at = row.end.min(at + 1);
        Some(cell)
    })
}

/// The range without spaces and tabs at its ends; the end if none remains.
pub(crate) fn trim(bytes: &[u8], range: Range<usize>) -> Range<usize> {
    let space = |&&b: &&u8| b == b' ' || b == b'\t';
    let start = range.start + bytes[range.clone()].iter().take_while(space).count();
    let end = range.end
        - bytes[start..range.end]
            .iter()
            .rev()
            .take_while(space)
            .count();
    start..end
}

/// Appends the alignments of a delimiter row and gives their number, if the row is
/// one. Appends nothing otherwise.
pub(crate) fn delimiter_row(
    source: &str,
    row: Range<usize>,
    out: &mut Vec<Alignment>,
) -> Option<usize> {
    let bytes = source.as_bytes();
    let plain = |b: &u8| matches!(b, b'|' | b':' | b'-' | b' ' | b'\t');
    if !bytes[row.clone()].iter().all(plain) {
        return None;
    }
    let start = out.len();
    let mut complete = true;
    let alignments = cells(source, row)
        .map(|cell| {
            let cell = &bytes[cell];
            let (left, cell) = match cell.strip_prefix(b":") {
                Some(rest) => (true, rest),
                None => (false, cell),
            };
            let (right, cell) = match cell.strip_suffix(b":") {
                Some(rest) => (true, rest),
                None => (false, cell),
            };
            let hyphens = !cell.is_empty() && cell.iter().all(|&b| b == b'-');
            hyphens.then_some(match (left, right) {
                (false, false) => Alignment::None,
                (true, false) => Alignment::Left,
                (true, true) => Alignment::Center,
                (false, true) => Alignment::Right,
            })
        })
        .map_while(|alignment| {
            complete = alignment.is_some();
            alignment
        });
    out.extend(alignments);
    if !complete {
        out.truncate(start);
    }
    complete.then(|| out.len() - start)
}
