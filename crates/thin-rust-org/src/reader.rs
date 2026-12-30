// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The lines of a document: headings, drawers, blocks, tables and list items.

use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use core::mem;
use core::ops::Range;

use thin_rust_byte_search::find_byte;

use crate::event::{Event, EventKind, PlanningKeyword, Priority};
use crate::inline::{Form, Inline, checkbox, counter};
use crate::scan::{Line, every, is_blank, passed, skip_blanks};
use crate::scan::{starts_with_any_case, tick, trim_end, word_end};
use crate::tags::is_tag_run;
use crate::{Limits, OrgError};

const BYTE_ORDER_MARK: &str = "\u{feff}";
const KEYWORDS: [(&[u8], PlanningKeyword); 3] = [
    (b"DEADLINE:", PlanningKeyword::Deadline),
    (b"SCHEDULED:", PlanningKeyword::Scheduled),
    (b"CLOSED:", PlanningKeyword::Closed),
];
const PROPERTIES: &[u8] = b"PROPERTIES";
const LOGBOOK: &[u8] = b"LOGBOOK";
const END: &[u8] = b"END";
const BLOCK_BEGIN: &[u8] = b"#+begin_";
const BLOCK_END: &[u8] = b"#+end_";
const DYNAMIC_BEGIN: &[u8] = b"#+begin:";
const DYNAMIC_END: &[u8] = b"#+end:";

/// The position of each task word in the caller's list.
type Words<'a> = BTreeMap<&'a [u8], usize>;

/// Check the caller's list against its limits.
pub(crate) fn task_words<S: AsRef<str>>(list: &[S], limits: Limits) -> Result<Words<'_>, OrgError> {
    if list.len() > limits.task_words {
        return Err(OrgError::TooManyTaskWords {
            count: list.len(),
            limit: limits.task_words,
            offset: limits.task_words,
        });
    }
    let mut words = BTreeMap::new();
    for (offset, word) in list.iter().enumerate() {
        let word = word.as_ref().as_bytes();
        if word.is_empty() {
            return Err(OrgError::EmptyTaskWord { offset });
        }
        if word.len() > limits.task_word_bytes {
            return Err(OrgError::TaskWordTooLong {
                length: word.len(),
                limit: limits.task_word_bytes,
                offset,
            });
        }
        words.entry(word).or_insert(offset);
    }
    Ok(words)
}

/// What stands before a line, as far as planning lines and property drawers ask.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Before {
    /// Nothing, or comment lines alone.
    Start,
    Heading,
    Planning,
    Other,
}

/// The kinds of block that the reader accepts. Each has its own last line.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Block {
    Comment,
    Source,
    Dynamic,
}

impl Block {
    /// The block of `name` after `#+begin_` or `#+end_`, in any letter case.
    const fn named(name: &[u8]) -> Option<Self> {
        if name.eq_ignore_ascii_case(b"comment") {
            Some(Self::Comment)
        } else if name.eq_ignore_ascii_case(b"src") {
            Some(Self::Source)
        } else {
            None
        }
    }

    /// The block that a line with this content ends.
    fn ended_by(content: &[u8]) -> Option<Self> {
        if starts_with_any_case(content, BLOCK_END) {
            Self::named(&content[BLOCK_END.len()..])
        } else {
            content
                .eq_ignore_ascii_case(DYNAMIC_END)
                .then_some(Self::Dynamic)
        }
    }
}

/// The answer of the last search for the line that ends a drawer or one kind of block.
/// It holds for every line that starts before `searched`.
#[derive(Clone, Copy)]
struct EndSearch {
    end: Option<usize>,
    searched: usize,
}

impl EndSearch {
    const NONE: Self = Self {
        end: None,
        searched: 0,
    };

    /// The answer for `line`: the first line after it and before the next heading that
    /// `ends` accepts.
    fn after(self, bytes: &[u8], line: Line, ends: impl Fn(Line) -> bool) -> Self {
        if line.start < self.searched {
            return self;
        }
        let mut at = line.next;
        while at < bytes.len() {
            let line = Line::at(bytes, at);
            if line.heading_level(bytes).is_some() {
                break;
            }
            if ends(line) {
                return Self {
                    end: Some(at),
                    searched: at,
                };
            }
            at = line.next;
        }
        Self {
            end: None,
            searched: at,
        }
    }
}

pub(crate) struct Reader<'a> {
    source: &'a str,
    bytes: &'a [u8],
    words: Words<'a>,
    limits: Limits,
    events: Vec<Event>,
    /// The end of the last event.
    at: usize,
    /// The level and the event of each heading that is open.
    open: Vec<(usize, usize)>,
    before: Before,
    /// The start of the line that ends the open drawer.
    drawer: Option<usize>,
    drawer_end: EndSearch,
    /// One search for each [`Block`].
    block_ends: [EndSearch; 3],
}

impl<'a> Reader<'a> {
    pub(crate) const fn new(source: &'a str, words: Words<'a>, limits: Limits) -> Self {
        Self {
            source,
            bytes: source.as_bytes(),
            words,
            limits,
            events: Vec::new(),
            at: 0,
            open: Vec::new(),
            before: Before::Start,
            drawer: None,
            drawer_end: EndSearch::NONE,
            block_ends: [EndSearch::NONE; 3],
        }
    }

    pub(crate) fn read(mut self) -> Result<Vec<Event>, OrgError> {
        self.read_lines()?;
        Ok(self.events)
    }

    fn read_lines(&mut self) -> Result<(), OrgError> {
        if self.source.starts_with(BYTE_ORDER_MARK) {
            self.emit(0..BYTE_ORDER_MARK.len(), EventKind::ByteOrderMark)?;
        }
        while self.at < self.bytes.len() {
            let line = Line::at(self.bytes, self.at);
            self.read_line(line)?;
            // After a form of several lines the reader is past this line already.
            self.fill(line.next)?;
        }
        Ok(())
    }

    /// Add an event, and one of text for the bytes before it.
    fn emit(&mut self, range: Range<usize>, kind: EventKind) -> Result<(), OrgError> {
        self.fill(range.start)?;
        self.push(range, kind)
    }

    fn whole(&mut self, line: Line, kind: EventKind) -> Result<(), OrgError> {
        self.emit(line.start..line.next, kind)
    }

    /// Cover the bytes up to `to` with text.
    fn fill(&mut self, to: usize) -> Result<(), OrgError> {
        if self.at < to {
            self.push(self.at..to, EventKind::Text)?;
        }
        Ok(())
    }

    fn push(&mut self, range: Range<usize>, kind: EventKind) -> Result<(), OrgError> {
        if self.events.len() == self.limits.occurrences {
            return Err(OrgError::TooManyOccurrences {
                limit: self.limits.occurrences,
                offset: range.start,
            });
        }
        self.at = range.end;
        self.events.push(Event { range, kind });
        Ok(())
    }

    fn read_line(&mut self, line: Line) -> Result<(), OrgError> {
        let before = mem::replace(&mut self.before, Before::Other);
        if let Some(level) = line.heading_level(self.bytes) {
            self.before = Before::Heading;
            return self.heading(line, level);
        }
        if self.drawer == Some(line.start) {
            self.drawer = None;
            return self.whole(line, EventKind::DrawerEnd);
        }
        let content = line.content(self.bytes);
        if before == Before::Heading
            && let Some((spelling, keyword)) = KEYWORDS
                .iter()
                .find(|(spelling, _)| starts_with_any_case(content, spelling))
        {
            self.before = Before::Planning;
            let end = line.text + spelling.len();
            self.emit(line.text..end, EventKind::Planning(*keyword))?;
            return self.inline(end..line.stop);
        }
        match content {
            [b'#', ..] => self.hash(line, before),
            [b':', ..] => self.colon(line, before),
            [b'|', b'-', ..] => self.whole(line, EventKind::TableRule),
            [b'|', ..] => {
                self.emit(line.text..line.text + 1, EventKind::TableRow)?;
                self.inline(line.text + 1..line.stop)
            }
            _ if is_border(content) => self.table_el(line),
            _ => self.item(line),
        }
    }

    fn heading(&mut self, line: Line, level: usize) -> Result<(), OrgError> {
        if level > self.limits.heading_level {
            return Err(OrgError::HeadingTooDeep {
                level,
                limit: self.limits.heading_level,
                offset: line.start,
            });
        }
        let stars = line.start..line.start + level + 1;
        let mut from = skip_blanks(self.bytes, stars.end, line.stop);
        let task = self.task_word(from, line.stop);
        if let Some((_, word)) = &task {
            from = skip_blanks(self.bytes, word.end, line.stop);
        }
        let cookie = priority(self.bytes, from, line.stop);
        if let Some((_, range)) = &cookie {
            from = skip_blanks(self.bytes, range.end, line.stop);
        }
        let mut end = trim_end(self.bytes, from, line.stop);
        let tags = self.tag_run(from, end);
        if let Some(tags) = &tags {
            end = trim_end(self.bytes, from, tags.start);
        }
        while self.open.last().is_some_and(|&(open, _)| open >= level) {
            self.open.pop();
        }
        let title = from..end;
        let kind = EventKind::Heading {
            level,
            title: title.clone(),
            parent: self.open.last().map(|&(_, event)| event),
        };
        self.emit(stars, kind)?;
        self.open.push((level, self.events.len() - 1));
        if let Some((index, word)) = task {
            self.emit(word, EventKind::TaskWord { index })?;
        }
        if let Some((priority, range)) = cookie {
            self.emit(range, EventKind::PriorityCookie(priority))?;
        }
        self.inline(title)?;
        tags.map_or(Ok(()), |tags| self.tags(&tags))
    }

    /// The configured word at `from`, which a space or the end of the line ends.
    fn task_word(&self, from: usize, to: usize) -> Option<(usize, Range<usize>)> {
        let rest = &self.bytes[from..to];
        let space = find_byte(rest, b' ');
        tick(passed(space, rest.len()));
        let word = &rest[..space.unwrap_or(rest.len())];
        let index = *self.words.get(word)?;
        Some((index, from..from + word.len()))
    }

    /// The last word of `from..to`, where it is a run of tags. A blank stands before it,
    /// so colons that touch the priority cookie are no tags.
    fn tag_run(&self, from: usize, to: usize) -> Option<Range<usize>> {
        let blank = self.bytes[from..to]
            .iter()
            .rposition(|&byte| is_blank(byte));
        tick(blank.map_or(to - from, |last| to - from - last));
        let start = blank.map_or(from, |last| from + last + 1);
        let alone = self.bytes[..start]
            .last()
            .is_some_and(|&byte| is_blank(byte));
        if !alone {
            return None;
        }
        tick(to - start);
        is_tag_run(self.source.get(start..to)?).then_some(start..to)
    }

    fn tags(&mut self, run: &Range<usize>) -> Result<(), OrgError> {
        let mut colon = run.start;
        while colon + 1 < run.end {
            let start = colon + 1;
            let length = find_byte(&self.bytes[start..run.end], b':');
            tick(passed(length, run.end - start));
            let end = length.map_or(run.end, |length| start + length);
            let stop = if end + 1 == run.end { run.end } else { end };
            self.emit(colon..stop, EventKind::Tag { name: start..end })?;
            colon = stop;
        }
        Ok(())
    }

    /// Add the form at `open` and return its end. The text before a refused form is an
    /// event too, so the limit on events comes before the refusal.
    fn add_form(
        &mut self,
        open: usize,
        form: Result<Form, OrgError>,
    ) -> Result<Option<usize>, OrgError> {
        match form {
            Ok(None) => Ok(None),
            Ok(Some((kind, end))) => {
                self.emit(open..end, kind)?;
                Ok(Some(end))
            }
            Err(error) => {
                self.fill(open)?;
                Err(error)
            }
        }
    }

    /// Read the forms inside a line. The bytes between them are left for the next event.
    fn inline(&mut self, range: Range<usize>) -> Result<(), OrgError> {
        let mut forms = Inline::new(&self.bytes[..range.end]);
        let mut from = range.start;
        while let Some(open) = forms.opening(from) {
            let end = self.add_form(open, forms.form(open))?;
            from = end.unwrap_or(open + 1);
        }
        Ok(())
    }

    /// Read a line that starts with a hash.
    fn hash(&mut self, line: Line, before: Before) -> Result<(), OrgError> {
        let content = line.content(self.bytes);
        if line.text + 1 == line.stop || self.bytes[line.text + 1] == b' ' {
            if before == Before::Start {
                self.before = Before::Start;
            }
            return self.whole(line, EventKind::Comment);
        }
        if starts_with_any_case(content, BLOCK_BEGIN) {
            let name = line.text + BLOCK_BEGIN.len();
            let name = name..word_end(self.bytes, name, line.end);
            if name.is_empty() {
                return self.inline(line.text..line.stop);
            }
            let Some(block) = Block::named(&self.bytes[name.clone()]) else {
                return Err(OrgError::UndecidedBlockName { offset: name.start });
            };
            let arguments = skip_blanks(self.bytes, name.end, line.end)..line.end;
            return self.block(line, block, EventKind::BlockBegin { name, arguments });
        }
        if starts_with_any_case(content, DYNAMIC_BEGIN) {
            let start = line.text + DYNAMIC_BEGIN.len();
            let arguments = skip_blanks(self.bytes, start, line.end)..line.end;
            let kind = EventKind::DynamicBlockBegin { arguments };
            return self.block(line, Block::Dynamic, kind);
        }
        if content.starts_with(b"#+") {
            let start = line.text + 2;
            let word = word_end(self.bytes, start, line.end);
            let length = find_byte(&self.bytes[start..word], b':');
            tick(passed(length, word - start));
            let colon = length.map(|length| start + length);
            if let Some(colon) = colon
                && colon > start
            {
                if !every(&self.bytes[start..colon], |byte| byte.is_ascii_graphic()) {
                    return Err(OrgError::UndecidedDirectiveName { offset: start });
                }
                let kind = EventKind::Directive {
                    name: start..colon,
                    value: skip_blanks(self.bytes, colon + 1, line.end)..line.end,
                };
                return self.whole(line, kind);
            }
        }
        self.inline(line.text..line.stop)
    }

    /// Read a block with its first line `line`, or that line as text where the block
    /// has no last line.
    fn block(&mut self, line: Line, block: Block, kind: EventKind) -> Result<(), OrgError> {
        let bytes = self.bytes;
        let search = self.block_ends[block as usize].after(bytes, line, |line| {
            Block::ended_by(line.content(bytes)) == Some(block)
        });
        self.block_ends[block as usize] = search;
        let bound = self.drawer.unwrap_or(bytes.len());
        let Some(end) = search.end.filter(|&end| end < bound) else {
            return self.inline(line.text..line.stop);
        };
        let end = Line::at(self.bytes, end);
        self.whole(line, kind)?;
        if line.next < end.start {
            self.emit(line.next..end.start, EventKind::BlockBody)?;
        }
        self.whole(end, EventKind::BlockEnd)
    }

    /// Read a line that starts with a colon.
    fn colon(&mut self, line: Line, before: Before) -> Result<(), OrgError> {
        let Some(name) = drawer_name(self.bytes, line) else {
            return self.inline(line.text..line.stop);
        };
        let spelling = &self.bytes[name.clone()];
        // The first end line closes the open drawer, so no other drawer has one.
        if self.drawer.is_some() {
            return self.inline(line.text..line.stop);
        }
        let bytes = self.bytes;
        self.drawer_end = self.drawer_end.after(bytes, line, |line| {
            drawer_name(bytes, line).is_some_and(|name| bytes[name].eq_ignore_ascii_case(END))
        });
        self.drawer = self.drawer_end.end;
        let Some(end) = self.drawer else {
            return self.inline(line.text..line.stop);
        };
        if spelling != PROPERTIES
            && spelling != LOGBOOK
            && !every(spelling, |byte| matches!(byte, b'-' | b'_'))
        {
            return Err(OrgError::UndecidedDrawerName { offset: name.start });
        }
        if spelling == PROPERTIES
            && before != Before::Other
            && self.is_property_drawer(line.next, end)
        {
            self.whole(line, EventKind::PropertyDrawer)?;
            return self.properties(end);
        }
        self.whole(line, EventKind::Drawer { name })
    }

    fn is_property_drawer(&self, mut from: usize, to: usize) -> bool {
        while from < to {
            let line = Line::at(self.bytes, from);
            if property_name(self.bytes, line).is_none() {
                return false;
            }
            from = line.next;
        }
        true
    }

    /// Read the lines up to `to`, which are all property lines.
    fn properties(&mut self, to: usize) -> Result<(), OrgError> {
        while self.at < to {
            let line = Line::at(self.bytes, self.at);
            let Some(name) = property_name(self.bytes, line) else {
                return Ok(());
            };
            if !every(&self.bytes[name.clone()], |byte| byte.is_ascii_graphic()) {
                return Err(OrgError::UndecidedPropertyName { offset: name.start });
            }
            let value = skip_blanks(self.bytes, name.end + 1, line.end)..line.end;
            self.whole(line, EventKind::Property { name, value })?;
        }
        Ok(())
    }

    /// Read a table.el table with its first border at `line`, or that line as text where
    /// no other border closes the table.
    fn table_el(&mut self, line: Line) -> Result<(), OrgError> {
        let mut end = None;
        let mut at = line.next;
        while at < self.bytes.len() {
            let line = Line::at(self.bytes, at);
            let content = line.content(self.bytes);
            if is_border(content) {
                end = Some(line.next);
            } else if content.first() != Some(&b'|') {
                break;
            }
            at = line.next;
        }
        match end {
            Some(end) => self.emit(line.start..end, EventKind::TableEl),
            None => Ok(()),
        }
    }

    /// Read a line that can be a list item.
    fn item(&mut self, line: Line) -> Result<(), OrgError> {
        let content = line.content(self.bytes);
        let digits = content.iter().take_while(|byte| byte.is_ascii_digit());
        let digits = digits.count();
        tick(content.len().min(digits + 1));
        let marker = match content.get(digits) {
            Some(b'.' | b')') if digits > 0 => digits + 1,
            Some(b'-' | b'+') if digits == 0 => 1,
            // A star at the margin is never a bullet.
            Some(b'*') if digits == 0 && line.start < line.text => 1,
            _ => 0,
        };
        let mut from = line.text + marker;
        let closed = from == line.stop || is_blank(self.bytes[from]);
        if marker == 0 || !closed {
            return self.inline(line.text..line.stop);
        }
        let numbered = digits > 0;
        self.emit(line.text..from, EventKind::ListItem { numbered })?;
        let text = &self.bytes[..line.stop];
        for mark in [counter, checkbox] {
            from = skip_blanks(text, from, line.stop);
            from = self.add_form(from, mark(text, from))?.unwrap_or(from);
        }
        self.inline(from..line.stop)
    }
}

/// The name between the two colons of a line that has nothing else.
fn drawer_name(bytes: &[u8], line: Line) -> Option<Range<usize>> {
    match line.content(bytes) {
        [b':', name @ .., b':'] if !name.is_empty() => {
            tick(name.len());
            let word = name.iter().all(|&byte| byte != b':' && !is_blank(byte));
            word.then_some(line.text + 1..line.end - 1)
        }
        _ => None,
    }
}

/// The name of a property line. Its first word has a colon at each end, and a space or
/// the end of the line after it.
fn property_name(bytes: &[u8], line: Line) -> Option<Range<usize>> {
    let end = word_end(bytes, line.text, line.stop);
    let closed = end == line.stop || bytes[end] == b' ';
    match bytes[line.text..end] {
        [b':', _, .., b':'] if closed => Some(line.text + 1..end - 1),
        _ => None,
    }
}

/// The priority cookie at `from`.
fn priority(bytes: &[u8], from: usize, to: usize) -> Option<(Priority, Range<usize>)> {
    let (priority, length) = match bytes[from..to] {
        [b'[', b'#', letter, b']', ..] if letter.is_ascii_alphabetic() => {
            (Priority::Letter(char::from(letter)), 4)
        }
        [b'[', b'#', digit, b']', ..] if digit.is_ascii_digit() => {
            (Priority::Number(digit - b'0'), 4)
        }
        [b'[', b'#', ten @ b'1'..=b'6', one, b']', ..] if one.is_ascii_digit() => {
            let number = (ten - b'0') * 10 + (one - b'0');
            (number <= 64).then_some((Priority::Number(number), 5))?
        }
        _ => return None,
    };
    Some((priority, from..from + length))
}

/// Whether `content` is the border of a table.el table: runs of dashes, each between two
/// plus signs.
fn is_border(content: &[u8]) -> bool {
    let Some(runs) = content
        .strip_prefix(b"+")
        .and_then(|rest| rest.strip_suffix(b"+"))
    else {
        return false;
    };
    // The split and the test of each run are one pass each.
    tick(2 * runs.len());
    runs.split(|&byte| byte == b'+')
        .all(|run| !run.is_empty() && run.iter().all(|&byte| byte == b'-'))
}

#[cfg(test)]
mod tests {
    use std::string::String;
    use std::vec::Vec;

    use crate::scan::counter::take;
    use crate::{Limits, parse};

    const OPEN: Limits = Limits {
        source_bytes: usize::MAX,
        occurrences: usize::MAX,
        heading_level: usize::MAX,
        task_words: 0,
        task_word_bytes: 0,
    };

    fn lines(count: usize, line: impl Fn(usize) -> String) -> String {
        (0..count).map(line).collect()
    }

    /// Sources whose first lines search far for a last line or a closing mark.
    fn far_searches(count: usize) -> Vec<(&'static str, String)> {
        let repeat = |text: &str| lines(count, |_| String::from(text));
        [
            (
                "blocks without a last line",
                repeat("#+begin_src\n#+begin_comment\n#+begin:\n"),
            ),
            (
                "one last line for many openers",
                repeat("#+BEGIN_SRC\n") + &repeat("#+end_src\n"),
            ),
            ("drawers without an end", repeat(":LOGBOOK:\n")),
            ("table borders", repeat("+--+\n|a\n\n")),
            ("descriptions", repeat("[[a][b")),
            ("citation styles", repeat("[cite/a")),
            ("dates", repeat("<2024-01-01 ")),
            ("brackets", repeat("[[")),
            (
                "a long counter",
                String::from("- [@") + &repeat("7") + "]\n",
            ),
        ]
        .into()
    }

    /// The most loops that pass one byte, by the derivation in `OPTIMIZATIONS.md`:
    /// seven splits of its line of three loops each, five star counts, four tests of a
    /// search ahead and seventeen loops of the forms.
    const STEPS_PER_BYTE: usize = 7 * 3 + 5 + 4 + 17;

    /// INVARIANT: the work is linear in the source, also where no search succeeds.
    #[test]
    fn each_byte_takes_a_bounded_number_of_steps() {
        for (case, source) in far_searches(256) {
            take();
            parse(&source, &[""; 0], OPEN).expect("no spelling is undecided");
            let steps = take();
            let bound = STEPS_PER_BYTE * source.len();
            assert!(
                steps <= bound,
                "{case}: {steps} steps, the bound is {bound}"
            );
        }
    }
}
