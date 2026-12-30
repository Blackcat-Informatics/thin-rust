// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Lines, blanks and searches. Each search counts its bytes in a test build.

use thin_rust_byte_search::{find_byte, find_byte2};

/// One line of the source.
#[derive(Clone, Copy)]
pub(crate) struct Line {
    pub(crate) start: usize,
    /// The first byte that is not a blank.
    pub(crate) text: usize,
    /// The end of the last byte that is not a blank. It equals `text` in a blank line.
    pub(crate) end: usize,
    /// The start of the line ending.
    pub(crate) stop: usize,
    /// The start of the next line.
    pub(crate) next: usize,
}

impl Line {
    /// The line of `bytes` that starts at `start`.
    pub(crate) fn at(bytes: &[u8], start: usize) -> Self {
        let rest = &bytes[start..];
        let length = find_byte2(rest, b'\n', b'\r').unwrap_or(rest.len());
        let stop = start + length;
        let next = match bytes[stop..] {
            [b'\r', b'\n', ..] => stop + 2,
            [_, ..] => stop + 1,
            [] => stop,
        };
        tick(next - start);
        let text = skip_blanks(bytes, start, stop);
        Self {
            start,
            text,
            end: trim_end(bytes, text, stop),
            stop,
            next,
        }
    }

    /// The line without the blanks around it.
    pub(crate) fn content<'a>(&self, bytes: &'a [u8]) -> &'a [u8] {
        &bytes[self.text..self.end]
    }

    /// The number of stars, where the line is a heading.
    pub(crate) fn heading_level(&self, bytes: &[u8]) -> Option<usize> {
        let line = &bytes[self.start..self.stop];
        let stars = line.iter().take_while(|&&byte| byte == b'*').count();
        tick(line.len().min(stars + 1));
        (stars > 0 && line.get(stars) == Some(&b' ')).then_some(stars)
    }
}

pub(crate) fn is_blank(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t')
}

/// The bytes that a search of `length` bytes passed, up to and with the one `found`.
pub(crate) fn passed(found: Option<usize>, length: usize) -> usize {
    found.map_or(length, |found| found + 1)
}

/// The first position from `from` to `to` without a blank.
pub(crate) fn skip_blanks(bytes: &[u8], from: usize, to: usize) -> usize {
    let found = bytes[from..to].iter().position(|&byte| !is_blank(byte));
    tick(passed(found, to - from));
    found.map_or(to, |length| from + length)
}

/// The end of `from..to` without the blanks at its end.
pub(crate) fn trim_end(bytes: &[u8], from: usize, to: usize) -> usize {
    let found = bytes[from..to].iter().rposition(|&byte| !is_blank(byte));
    tick(found.map_or(to - from, |last| to - from - last));
    found.map_or(from, |last| from + last + 1)
}

/// The end of the word that starts at `from`.
pub(crate) fn word_end(bytes: &[u8], from: usize, to: usize) -> usize {
    let found = bytes[from..to].iter().position(|&byte| is_blank(byte));
    tick(passed(found, to - from));
    found.map_or(to, |length| from + length)
}

/// Whether every byte is `allowed`.
pub(crate) fn every(bytes: &[u8], allowed: impl Fn(u8) -> bool) -> bool {
    tick(bytes.len());
    bytes.iter().all(|&byte| allowed(byte))
}

/// Whether `bytes` starts with the ASCII `prefix` in any letter case.
pub(crate) fn starts_with_any_case(bytes: &[u8], prefix: &[u8]) -> bool {
    bytes
        .get(..prefix.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(prefix))
}

/// Whether `bytes` is a nonempty run of ASCII digits.
pub(crate) fn is_number(bytes: &[u8]) -> bool {
    !bytes.is_empty() && bytes.iter().all(u8::is_ascii_digit)
}

/// The next place of a mark in one line, for positions that only grow. The answer is
/// kept until a position passes it, so all searches together read the line once.
pub(crate) struct Next {
    mark: u8,
    /// Whether the mark stands twice.
    pair: bool,
    /// The answer for every position since the last search. The end of the line says
    /// that there is none.
    found: Option<usize>,
}

impl Next {
    pub(crate) const fn new(mark: u8, pair: bool) -> Self {
        Self {
            mark,
            pair,
            found: None,
        }
    }

    /// The first mark in `line` at or after `from`.
    pub(crate) fn after(&mut self, line: &[u8], from: usize) -> Option<usize> {
        let found = match self.found {
            Some(found) if found >= from => found,
            _ => {
                let found = self.search(line, from);
                tick(line.len().min(found + 1).saturating_sub(from));
                self.found = Some(found);
                found
            }
        };
        (found < line.len()).then_some(found)
    }

    fn search(&self, line: &[u8], mut from: usize) -> usize {
        while let Some(length) = line.get(from..).and_then(|rest| find_byte(rest, self.mark)) {
            let at = from + length;
            if !self.pair || line.get(at + 1) == Some(&self.mark) {
                return at;
            }
            from = at + 1;
        }
        line.len()
    }
}

#[cfg(not(test))]
#[inline]
pub(crate) const fn tick(_: usize) {}

#[cfg(test)]
pub(crate) use counter::tick;

#[cfg(test)]
pub(crate) mod counter {
    use core::cell::Cell;

    std::thread_local! {
        static STEPS: Cell<usize> = const { Cell::new(0) };
    }

    pub(crate) fn tick(steps: usize) {
        STEPS.with(|total| total.set(total.get() + steps));
    }

    /// The steps since the last call on this thread.
    pub(crate) fn take() -> usize {
        STEPS.with(Cell::take)
    }
}
