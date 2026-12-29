// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Lines, and the shapes that a line has on its own.
//!
//! A blank is a space or a tab.

use core::ops::Range;

use thin_rust_byte_search::find_byte2;

/// One line of a source.
#[derive(Clone, Copy)]
pub(crate) struct Line<'s> {
    pub(crate) source: &'s str,
    /// The offset of the first byte.
    pub(crate) start: usize,
    /// The offset of the line ending, or of the end of the source.
    pub(crate) stop: usize,
    /// The offset of the next line.
    pub(crate) end: usize,
}

impl<'s> Line<'s> {
    /// The line that begins at `start`, which is below the length of the source.
    pub(crate) fn at(source: &'s str, start: usize) -> Self {
        let bytes = source.as_bytes();
        let stop = bytes
            .get(start..)
            .and_then(|rest| find_byte2(rest, b'\n', b'\r'))
            .map_or(bytes.len(), |found| start + found);
        let end = match bytes.get(stop) {
            Some(b'\r') if bytes.get(stop + 1) == Some(&b'\n') => stop + 2,
            Some(_) => stop + 1,
            None => stop,
        };
        #[cfg(test)]
        crate::work::visited(end - start);
        Self {
            source,
            start,
            stop,
            end,
        }
    }

    pub(crate) fn text(&self, range: Range<usize>) -> &'s str {
        self.source.get(range).unwrap_or_default()
    }

    pub(crate) fn byte(&self, at: usize) -> Option<u8> {
        (at < self.stop).then(|| self.source.as_bytes().get(at).copied())?
    }

    /// The first offset at or after `at` that holds no blank.
    pub(crate) fn skip_blanks(&self, mut at: usize) -> usize {
        while matches!(self.byte(at), Some(b' ' | b'\t')) {
            at += 1;
        }
        at
    }

    /// `range` without the blanks at its two ends.
    pub(crate) fn trim(&self, range: Range<usize>) -> Range<usize> {
        let blank = |c| c == ' ' || c == '\t';
        let text = self.text(range.clone());
        let start = range.start + (text.len() - text.trim_start_matches(blank).len());
        start..start + text.trim_matches(blank).len()
    }

    /// The line without its indentation, its trailing blanks and its ending.
    pub(crate) fn body(&self) -> Range<usize> {
        self.trim(self.start..self.stop)
    }

    /// The offset after `prefix` where it stands at `at`, in any ASCII letter case.
    pub(crate) fn keyword(&self, at: usize, prefix: &str) -> Option<usize> {
        let end = at + prefix.len();
        let found = self.source.as_bytes().get(at..end)?;
        (end <= self.stop && found.eq_ignore_ascii_case(prefix.as_bytes())).then_some(end)
    }

    /// The number of stars of a heading.
    pub(crate) fn heading(&self) -> Option<usize> {
        let mut at = self.start;
        while self.byte(at) == Some(b'*') {
            at += 1;
        }
        (at > self.start && self.byte(at) == Some(b' ')).then(|| at - self.start)
    }

    /// Whether this is the end line of a drawer.
    pub(crate) fn is_drawer_end(&self) -> bool {
        self.text(self.body()).eq_ignore_ascii_case(":end:")
    }

    /// Whether this is the end line of a dynamic block.
    pub(crate) fn is_dynamic_end(&self) -> bool {
        self.text(self.body()).eq_ignore_ascii_case("#+end:")
    }

    /// The name of the block that this line ends.
    pub(crate) fn block_end(&self) -> Option<Range<usize>> {
        let body = self.body();
        let name = self.keyword(body.start, "#+end_")?..body.end;
        let text = self.text(name.clone());
        (!text.is_empty() && !text.contains([' ', '\t'])).then_some(name)
    }

    /// The name and the parameters of the block that this line begins.
    pub(crate) fn block_start(&self) -> Option<(Range<usize>, Range<usize>)> {
        let body = self.body();
        let from = self.keyword(body.start, "#+begin_")?;
        let mut at = from;
        while at < body.end && !matches!(self.byte(at), Some(b' ' | b'\t')) {
            at += 1;
        }
        (at > from).then(|| (from..at, self.trim(at..body.end)))
    }

    /// The parameters of the dynamic block that this line begins.
    pub(crate) fn dynamic_start(&self) -> Option<Range<usize>> {
        let body = self.body();
        let from = self.keyword(body.start, "#+begin:")?;
        Some(self.trim(from..body.end))
    }

    /// The name of a line `:name:` that could begin a drawer, and whether it
    /// does under any set of drawer name characters.
    pub(crate) fn drawer_name(&self) -> Option<(Range<usize>, bool)> {
        let body = self.body();
        let text = self.text(body.clone());
        let name = text.strip_prefix(':')?.strip_suffix(':')?;
        if name.is_empty() || name.eq_ignore_ascii_case("end") || name.contains([' ', '\t']) {
            return None;
        }
        // The drawers that the profile names, and names of `-` and `_` alone: these
        // are the same under either held set, so the drawer is known without it.
        let known = name.eq_ignore_ascii_case("properties")
            || name.eq_ignore_ascii_case("logbook")
            || name.bytes().all(|b| matches!(b, b'-' | b'_'));
        Some((body.start + 1..body.end - 1, known))
    }

    /// The key and the value of a property line.
    pub(crate) fn property(&self) -> Option<(Range<usize>, Range<usize>)> {
        let from = self.skip_blanks(self.start);
        let mut at = from;
        while !matches!(self.byte(at), None | Some(b' ' | b'\t')) {
            at += 1;
        }
        let name = self.text(from..at).strip_prefix(':')?.strip_suffix(':')?;
        (!name.is_empty() && self.byte(at) != Some(b'\t'))
            .then(|| (from + 1..at - 1, self.trim(at..self.stop)))
    }

    /// Whether this is a border line of a table.el table.
    pub(crate) fn is_border(&self) -> bool {
        let text = self.text(self.body()).as_bytes();
        matches!(text, [b'+', .., b'+'])
            && text.contains(&b'-')
            && text.iter().all(|&b| matches!(b, b'+' | b'-'))
    }

    /// Whether this line can stand in a table.el table.
    pub(crate) fn is_table_el_body(&self) -> bool {
        matches!(self.byte(self.body().start), Some(b'|' | b'+'))
    }
}
