// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The structure of the lines.
//!
//! The reader takes one line after another. At most one dynamic block, one drawer
//! and one block are open, each with the start of its end line, which is found
//! when it opens.

use alloc::vec::Vec;
use core::ops::Range;

use crate::ends::{BlockEnds, NextLine};
use crate::line::Line;
use crate::{Checkbox, Event, EventKind, Limits, OrgError, Planning};

/// Where the next line stands, as far as planning lines and property drawers ask.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Spot {
    /// The start of the source, with comment lines at most before it.
    Zeroth,
    AfterHeading,
    AfterPlanning,
    Elsewhere,
}

pub(crate) struct Reader<'s, 'w, S> {
    pub(crate) source: &'s str,
    pub(crate) words: &'w [S],
    pub(crate) limits: Limits,
    events: Vec<Event>,
    spot: Spot,
    /// The level and the event of each open heading.
    pub(crate) headings: Vec<(usize, usize)>,
    /// The end line of the open dynamic block.
    dynamic: Option<usize>,
    /// The end line of the open drawer, and whether it is a property drawer.
    drawer: Option<(usize, bool)>,
    /// The end line of the open block.
    block: Option<usize>,
    /// The last border line of the open table.el table.
    table: Option<usize>,
    dynamic_ends: NextLine,
    drawer_ends: NextLine,
    block_ends: BlockEnds,
    /// The end of the last run of lines that was searched for a table.el border.
    table_run: usize,
}

pub(crate) fn read<S: AsRef<str>>(
    source: &str,
    words: &[S],
    limits: Limits,
) -> Result<Vec<Event>, OrgError> {
    let mut reader = Reader {
        source,
        words,
        limits,
        events: Vec::new(),
        spot: Spot::Zeroth,
        headings: Vec::new(),
        dynamic: None,
        drawer: None,
        block: None,
        table: None,
        dynamic_ends: NextLine::default(),
        drawer_ends: NextLine::default(),
        block_ends: BlockEnds::default(),
        table_run: 0,
    };
    let mut at = 0;
    if source.starts_with('\u{feff}') {
        at = '\u{feff}'.len_utf8();
        reader.push(0..at, EventKind::ByteOrderMark)?;
    }
    while at < source.len() {
        let line = Line::at(source, at);
        reader.line(&line)?;
        at = line.end;
    }
    Ok(reader.events)
}

impl<S: AsRef<str>> Reader<'_, '_, S> {
    /// The number of events, which is the index of the next one.
    pub(crate) fn count(&self) -> usize {
        self.events.len()
    }

    /// Adds an event, unless it covers nothing.
    pub(crate) fn push(&mut self, range: Range<usize>, kind: EventKind) -> Result<(), OrgError> {
        if range.is_empty() {
            return Ok(());
        }
        if self.events.len() >= self.limits.occurrences {
            return Err(OrgError::TooManyOccurrences {
                offset: range.start,
                limit: self.limits.occurrences,
            });
        }
        self.events.push(Event { range, kind });
        Ok(())
    }

    fn whole(&mut self, line: &Line<'_>, kind: EventKind) -> Result<(), OrgError> {
        self.push(line.start..line.end, kind)
    }

    fn line(&mut self, line: &Line<'_>) -> Result<(), OrgError> {
        let spot = core::mem::replace(&mut self.spot, Spot::Elsewhere);
        if let Some(end) = self.block {
            if line.start < end {
                return self.whole(line, EventKind::BlockLine);
            }
            self.block = None;
            return self.whole(line, EventKind::BlockEnd);
        }
        if let Some((end, true)) = self.drawer
            && line.start < end
        {
            let (name, value) = line.property().unwrap_or_default();
            return self.whole(line, EventKind::Property { name, value });
        }
        if let Some(last) = self.table {
            if line.start >= last {
                self.table = None;
            }
            return self.whole(line, EventKind::TableElLine);
        }
        if let Some(level) = line.heading() {
            self.spot = Spot::AfterHeading;
            return self.heading(line, level);
        }
        if self.drawer.is_some_and(|(end, _)| end == line.start) {
            self.drawer = None;
            return self.whole(line, EventKind::DrawerEnd);
        }
        if self.dynamic == Some(line.start) {
            self.dynamic = None;
            return self.whole(line, EventKind::DynamicBlockEnd);
        }
        self.element(line, spot)
    }

    /// A line that closes nothing and is no heading.
    fn element(&mut self, line: &Line<'_>, spot: Spot) -> Result<(), OrgError> {
        let body = line.body();
        let text = line.text(body.clone());
        // The untrimmed line, where a tab after the hash still stands.
        let hash = line.text(body.start..line.stop);
        if hash == "#" || hash.starts_with("# ") {
            if spot == Spot::Zeroth {
                self.spot = Spot::Zeroth;
            }
            let from = (body.start + 2).min(line.stop);
            let text = from..line.stop;
            return self.whole(line, EventKind::Comment { text });
        }
        if text.starts_with("#+") {
            return self.hash_plus(line);
        }
        if let Some((name, known)) = line.drawer_name()
            && self.open_drawer(line, name, known, spot)?
        {
            return Ok(());
        }
        if spot == Spot::AfterHeading && self.planning(line)? {
            self.spot = Spot::AfterPlanning;
            return Ok(());
        }
        if line.is_border() && self.open_table(line) {
            return self.whole(line, EventKind::TableElLine);
        }
        if text.starts_with('|') {
            let after = line.skip_blanks(body.start + 1);
            self.push(line.start..after, EventKind::TableRow)?;
            return self.inline(line, after);
        }
        if self.list_item(line, body.start)? {
            return Ok(());
        }
        self.inline(line, line.start)
    }

    /// The end of the innermost open dynamic block or drawer.
    fn bound(&self) -> usize {
        let dynamic = self.dynamic.unwrap_or(usize::MAX);
        dynamic.min(self.drawer.map_or(usize::MAX, |(end, _)| end))
    }

    fn hash_plus(&mut self, line: &Line<'_>) -> Result<(), OrgError> {
        if let Some(parameters) = line.dynamic_start() {
            let end = self
                .dynamic_ends
                .find(self.source, line.end, Line::is_dynamic_end)
                .filter(|&end| self.dynamic.is_none() && end < self.bound());
            let Some(end) = end else {
                return self.inline(line, line.start);
            };
            self.dynamic = Some(end);
            return self.whole(line, EventKind::DynamicBlockStart { parameters });
        }
        if let Some((name, parameters)) = line.block_start() {
            let end = self
                .block_ends
                .find(self.source, line.end, line.text(name.clone()))
                .filter(|&end| end < self.bound());
            let Some(end) = end else {
                return self.inline(line, line.start);
            };
            self.block = Some(end);
            return self.whole(line, EventKind::BlockStart { name, parameters });
        }
        let body = line.body();
        let from = body.start + 2;
        if let Some((name, _)) = line.text(from..body.end).split_once(':')
            && !name.is_empty()
            && !name.contains([' ', '\t'])
        {
            if !name.bytes().all(|b| b.is_ascii_graphic()) {
                return Err(OrgError::UndecidedDirectiveName { offset: line.start });
            }
            let name = from..from + name.len();
            let value = line.trim(name.end + 1..body.end);
            return self.whole(line, EventKind::Directive { name, value });
        }
        self.inline(line, line.start)
    }

    /// Opens a drawer at this line if its end line follows.
    fn open_drawer(
        &mut self,
        line: &Line<'_>,
        name: Range<usize>,
        known: bool,
        spot: Spot,
    ) -> Result<bool, OrgError> {
        if self.drawer.is_some() {
            return Ok(false);
        }
        let end = self
            .drawer_ends
            .find(self.source, line.end, Line::is_drawer_end)
            .filter(|&end| end < self.bound());
        let Some(end) = end else {
            return Ok(false);
        };
        if !known {
            return Err(OrgError::UndecidedDrawerName { offset: line.start });
        }
        let property = spot != Spot::Elsewhere
            && line.text(name.clone()).eq_ignore_ascii_case("properties")
            && only_properties(self.source, line.end, end);
        self.drawer = Some((end, property));
        let kind = if property {
            EventKind::PropertyDrawerStart { name }
        } else {
            EventKind::DrawerStart { name }
        };
        self.whole(line, kind)?;
        Ok(true)
    }

    fn planning(&mut self, line: &Line<'_>) -> Result<bool, OrgError> {
        const KEYWORDS: [(&str, Planning); 3] = [
            ("CLOSED:", Planning::Closed),
            ("DEADLINE:", Planning::Deadline),
            ("SCHEDULED:", Planning::Scheduled),
        ];
        let from = line.skip_blanks(line.start);
        let found = KEYWORDS
            .iter()
            .find_map(|&(word, keyword)| Some((line.keyword(from, word)?, keyword)));
        let Some((after, keyword)) = found else {
            return Ok(false);
        };
        let after = line.skip_blanks(after);
        self.push(line.start..after, EventKind::Planning { keyword })?;
        self.inline(line, after)?;
        Ok(true)
    }

    /// Opens a table.el table at a border line if another border line closes it.
    fn open_table(&mut self, line: &Line<'_>) -> bool {
        if line.start < self.table_run {
            return false;
        }
        let mut at = line.end;
        let mut last = None;
        while at < self.source.len() {
            let next = Line::at(self.source, at);
            if !next.is_table_el_body() {
                break;
            }
            if next.is_border() {
                last = Some(at);
            }
            at = next.end;
        }
        self.table_run = at;
        self.table = last;
        last.is_some()
    }

    fn list_item(&mut self, line: &Line<'_>, from: usize) -> Result<bool, OrgError> {
        let mut at = from;
        while line.byte(at).is_some_and(|b| b.is_ascii_digit()) {
            at += 1;
        }
        let bullet = if at > from {
            matches!(line.byte(at), Some(b'.' | b')'))
        } else {
            // A star without indentation is no bullet.
            match line.byte(at) {
                Some(b'-' | b'+') => true,
                Some(b'*') => from > line.start,
                _ => false,
            }
        };
        if !bullet || !separated(line, at + 1) {
            return Ok(false);
        }
        let mut after = line.skip_blanks(at + 1);
        self.push(
            line.start..after,
            EventKind::ListItem {
                bullet: from..at + 1,
            },
        )?;
        if let Some((value, end)) = counter(line, after) {
            let next = line.skip_blanks(end);
            self.push(after..next, EventKind::Counter { value })?;
            after = next;
        }
        if let Some(state) = checkbox(line, after) {
            let next = line.skip_blanks(after + 3);
            self.push(after..next, EventKind::Checkbox { state })?;
            after = next;
        }
        self.inline(line, after)?;
        Ok(true)
    }
}

/// Whether a blank or the end of the line stands at `at`.
fn separated(line: &Line<'_>, at: usize) -> bool {
    matches!(line.byte(at), None | Some(b' ' | b'\t'))
}

/// The value of a counter at `at` and the offset after it.
fn counter(line: &Line<'_>, at: usize) -> Option<(Range<usize>, usize)> {
    let mut from = at + 2;
    if line.text(at..from) != "[@" {
        return None;
    }
    if line.text(from..line.stop).starts_with("start:") {
        from += "start:".len();
    }
    let mut end = from;
    while line.byte(end).is_some_and(|b| b.is_ascii_digit()) {
        end += 1;
    }
    if end == from && line.byte(end).is_some_and(|b| b.is_ascii_alphabetic()) {
        end += 1;
    }
    (end > from && line.byte(end) == Some(b']') && separated(line, end + 1))
        .then_some((from..end, end + 1))
}

fn checkbox(line: &Line<'_>, at: usize) -> Option<Checkbox> {
    let state = match line.text(at..line.stop).as_bytes() {
        [b'[', b' ', b']', ..] => Checkbox::Empty,
        [b'[', b'-', b']', ..] => Checkbox::Partial,
        [b'[', b'X' | b'x', b']', ..] => Checkbox::Checked,
        _ => return None,
    };
    separated(line, at + 3).then_some(state)
}

/// Whether every line from `from` to `end` is a property line.
fn only_properties(source: &str, mut from: usize, end: usize) -> bool {
    while from < end {
        let line = Line::at(source, from);
        if line.property().is_none() {
            return false;
        }
        from = line.end;
    }
    true
}
