// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use crate::tables::{Mark, Tables};
use crate::work::count;
use crate::{Event, Form, Kind, Limit, Place, ReadError, ScalarKind, scan};
use alloc::{borrow::Cow, string::String, vec::Vec};

/// The limits of a [`Reader`]. A count equal to its limit is accepted.
/// The type has no `Default`, so a caller states each field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadLimits {
    /// Bytes of the input.
    pub input_bytes: u64,
    /// Source bytes of one scalar or one key segment, with its delimiters.
    pub scalar_bytes: u64,
    /// Arrays and inline tables open at the same time. Headers and dotted keys
    /// do not count.
    pub depth: u64,
    /// Events of the document.
    pub events: u64,
    /// For each name that the document defines, the bytes of the decoded name
    /// plus 16. The total only grows. It is a unit of account and not a measure
    /// of the memory in use.
    pub retained_bytes: u64,
}

/// One event with its byte range in the input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Located<'a> {
    /// The event, as a [`Writer`](crate::Writer) takes it.
    pub event: Event<'a>,
    /// The decoded name of a key segment or the decoded text of a string, and
    /// `None` for every other event. It borrows from the input unless the source
    /// has an escape.
    pub text: Option<Cow<'a, str>>,
    /// The offset of the first byte.
    pub start: usize,
    /// The offset one past the last byte. It equals `start` for
    /// [`Event::HeaderEnd`] alone.
    pub end: usize,
}

/// Read one TOML document and give its [`Located`] events in document order,
/// one for each call of [`next_event`](Self::next_event). A header, a key or a
/// scalar is checked before its first event, and what comes after it is checked
/// by later calls.
///
/// ```
/// use thin_rust_toml::{Event, ReadLimits, Reader};
///
/// let limits = ReadLimits {
///     input_bytes: 1024,
///     scalar_bytes: 256,
///     depth: 8,
///     events: 100,
///     retained_bytes: 1024,
/// };
/// let mut reader = Reader::new(b"port = 0x1F90", limits);
/// let mut ports = Vec::new();
/// while let Some(located) = reader.next_event()? {
///     if let Event::Scalar { source, .. } = located.event {
///         ports.push((source, located.start));
///     }
/// }
/// assert_eq!(ports, [("0x1F90", 7)]);
/// # Ok::<(), thin_rust_toml::ReadError>(())
/// ```
#[derive(Debug)]
pub struct Reader<'a> {
    /// The input up to the first character that no document can have.
    text: &'a str,
    /// Whether `text` is the whole input.
    whole: bool,
    limits: ReadLimits,
    at: usize,
    state: State,
    open: Vec<Container>,
    tables: Tables,
    events: u64,
    /// The segments of the last header or key. Those from `returned` on are
    /// still to be returned, and then the end of a header.
    segments: Vec<Segment>,
    returned: usize,
    header_end: Option<usize>,
    failure: Option<ReadError>,
}

/// What can stand at the current offset, apart from blank space.
#[derive(Debug, Clone, Copy)]
enum State {
    /// A statement, a comment or the end.
    Statement,
    /// A comment, a newline or the end.
    StatementEnd,
    /// The value of a key, on the same line.
    Value,
    /// An item of the innermost container, or its end.
    Item,
    /// A comma, or the end of the innermost container.
    ItemEnd,
}

#[derive(Debug, Clone, Copy)]
enum Container {
    Array,
    Table(Mark),
}

#[derive(Debug)]
struct Segment {
    form: Form,
    start: usize,
    end: usize,
    /// The decoded name if the source has an escape.
    owned: Option<String>,
}

impl Segment {
    /// The name in `text` if the source has no escape: the source without its
    /// quotes.
    fn borrowed<'a>(&self, text: &'a str) -> &'a str {
        let quote = usize::from(self.form != Form::Bare);
        scan::slice(text, self.start + quote, self.end - quote)
    }
}

/// A refusal before its place is known.
struct Fault {
    kind: Kind,
    offset: usize,
}

const fn syntax(offset: usize) -> Fault {
    Fault {
        kind: Kind::Syntax,
        offset,
    }
}

const fn over(limit: Limit, attempted: u64, offset: usize) -> Fault {
    Fault {
        kind: Kind::Limit { limit, attempted },
        offset,
    }
}

/// The result of one step.
enum Step<'a> {
    Event(Located<'a>),
    /// The step had no event.
    Passed,
    End,
}

const fn located(event: Event<'_>, start: usize, end: usize) -> Step<'_> {
    Step::Event(Located {
        event,
        text: None,
        start,
        end,
    })
}

/// `limit` as a length, if `length` is over it.
fn excess(limit: u64, length: usize) -> Option<usize> {
    usize::try_from(limit).ok().filter(|&limit| limit < length)
}

/// Count the events of a step. `offset` gives the start of each by its index in
/// the step.
fn admit(
    events: &mut u64,
    limit: u64,
    added: usize,
    offset: impl Fn(usize) -> usize,
) -> Result<(), Fault> {
    if let Some(index) = excess(limit - *events, added) {
        return Err(over(Limit::Events, limit + 1, offset(index)));
    }
    *events += added as u64;
    Ok(())
}

/// Storage that a reader uses for its names, its open containers and the segments of
/// a key. A reader takes it with [`Reader::new_in`] and gives it back with
/// [`Reader::into_scratch`]. The next document then uses the same storage. Decoded
/// text goes to the caller in [`Located::text`] and is no part of it.
#[derive(Debug, Default)]
pub struct ReadScratch {
    open: Vec<Container>,
    tables: Tables,
    segments: Vec<Segment>,
}

impl ReadScratch {
    /// Empty storage. The first document that uses it allocates.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The bytes of capacity that the storage holds, whether in use or not.
    #[must_use]
    pub fn capacity_bytes(&self) -> usize {
        self.tables.capacity_bytes()
            + self.open.capacity() * size_of::<Container>()
            + self.segments.capacity() * size_of::<Segment>()
    }

    /// Gives back all of the storage. The next document allocates again.
    pub fn release_capacity(&mut self) {
        *self = Self::default();
    }
}

impl<'a> Reader<'a> {
    /// Read `input` under `limits`.
    ///
    /// This call passes over the whole input to find the first bytes that are not
    /// UTF-8 and the first U+007F, unless the input is over `input_bytes`. It
    /// reports nothing: [`next_event`](Self::next_event) gives the refusal of an
    /// input over the limit on its first call, and the refusal of such a
    /// character when it reaches it.
    #[must_use]
    pub fn new(input: &'a [u8], limits: ReadLimits) -> Self {
        Self::new_in(input, limits, ReadScratch::new())
    }

    /// Read `input` under `limits`, in the storage of `scratch`. The names of an
    /// earlier document in it are forgotten.
    #[must_use]
    pub fn new_in(input: &'a [u8], limits: ReadLimits, scratch: ReadScratch) -> Self {
        let ReadScratch {
            mut open,
            mut tables,
            mut segments,
        } = scratch;
        open.clear();
        tables.reset(limits.retained_bytes);
        segments.clear();
        let failure = excess(limits.input_bytes, input.len()).map(|offset| ReadError {
            kind: Kind::Limit {
                limit: Limit::InputBytes,
                attempted: input.len() as u64,
            },
            offset,
            place: None,
        });
        let text = if failure.is_none() {
            scan::admissible(input)
        } else {
            ""
        };
        Self {
            text,
            whole: text.len() == input.len(),
            limits,
            at: 0,
            state: State::Statement,
            open,
            tables,
            events: 0,
            segments,
            returned: 0,
            header_end: None,
            failure,
        }
    }

    /// Gives back the storage of this reader for the next document, and drops
    /// the reader.
    #[must_use]
    pub fn into_scratch(self) -> ReadScratch {
        let mut segments = self.segments;
        // The decoded names that the caller did not take are no scratch.
        segments.clear();
        ReadScratch {
            open: self.open,
            tables: self.tables,
            segments,
        }
    }

    /// The next event, or `None` at the end of a complete document. Each later
    /// call after the end gives `None` again.
    ///
    /// Each call checks the grammar, the values and the names of the part that it
    /// reads, and no error of a later part shows before the reader comes to it. A
    /// caller that needs a whole document reads to the end and drops the earlier
    /// events if an error comes.
    ///
    /// # Errors
    ///
    /// The first refusal, which each later call gives again.
    pub fn next_event(&mut self) -> Result<Option<Located<'a>>, ReadError> {
        if let Some(failure) = self.failure {
            return Err(failure);
        }
        if let Some(event) = self.pending() {
            count(1);
            return Ok(Some(event));
        }
        loop {
            count(1);
            match self.step() {
                Ok(Step::Event(event)) => return Ok(Some(event)),
                Ok(Step::Passed) => {}
                Ok(Step::End) => return Ok(None),
                Err(Fault { kind, offset }) => {
                    let failure = ReadError {
                        kind,
                        offset,
                        place: Some(place(self.text, offset)),
                    };
                    self.failure = Some(failure);
                    return Err(failure);
                }
            }
        }
    }

    /// The next event of a header or a key that is already checked.
    fn pending(&mut self) -> Option<Located<'a>> {
        if let Some(segment) = self.segments.get_mut(self.returned) {
            self.returned += 1;
            let Segment {
                form, start, end, ..
            } = *segment;
            let name = match segment.owned.take() {
                Some(name) => Cow::Owned(name),
                None => Cow::Borrowed(segment.borrowed(self.text)),
            };
            return Some(Located {
                event: Event::KeySegment {
                    form,
                    source: scan::slice(self.text, start, end),
                },
                text: Some(name),
                start,
                end,
            });
        }
        self.header_end.take().map(|end| Located {
            event: Event::HeaderEnd,
            text: None,
            start: end,
            end,
        })
    }

    fn byte(&self) -> Option<u8> {
        self.text.as_bytes().get(self.at).copied()
    }

    fn skip_blank(&mut self) {
        self.at = scan::blank_end(self.text.as_bytes(), self.at);
    }

    fn skip_newline(&mut self) -> Result<(), Fault> {
        self.at = scan::newline(self.text.as_bytes(), self.at).map_err(syntax)?;
        Ok(())
    }

    /// Skip blank space and newlines.
    fn skip_lines(&mut self) -> Result<(), Fault> {
        loop {
            self.skip_blank();
            let from = self.at;
            self.skip_newline()?;
            if self.at == from {
                return Ok(());
            }
        }
    }

    fn step(&mut self) -> Result<Step<'a>, Fault> {
        match self.state {
            State::Statement | State::Item | State::ItemEnd => self.skip_lines()?,
            State::StatementEnd | State::Value => self.skip_blank(),
        }
        let at = self.at;
        let byte = self.byte();
        match (self.state, byte) {
            (State::Statement | State::StatementEnd, None) if self.whole => Ok(Step::End),
            (_, None) => Err(syntax(at)),
            (State::Value, Some(_)) => self.value(),
            (_, Some(b'#')) => self.comment(),
            (State::Statement, Some(b'[')) => self.key(true),
            (State::Statement, _) => self.key(false),
            (State::StatementEnd, Some(b'\n' | b'\r')) => {
                self.skip_newline()?;
                self.state = State::Statement;
                Ok(Step::Passed)
            }
            (State::StatementEnd, _) => Err(syntax(at)),
            (State::Item | State::ItemEnd, Some(byte)) => self.contained(byte),
        }
    }

    /// An item, a comma or the end of the innermost container.
    fn contained(&mut self, byte: u8) -> Result<Step<'a>, Fault> {
        let at = self.at;
        let after_item = matches!(self.state, State::ItemEnd);
        match (self.open.last(), byte) {
            (Some(Container::Array), b']') => {
                self.admit_event(at)?;
                self.open.pop();
                self.at += 1;
                self.end_value();
                Ok(located(Event::ArrayEnd, at, at + 1))
            }
            (Some(&Container::Table(mark)), b'}') => {
                self.admit_event(at)?;
                self.open.pop();
                self.tables.close_inline(mark);
                self.at += 1;
                self.end_value();
                Ok(located(Event::InlineTableEnd, at, at + 1))
            }
            (_, b',') if after_item => {
                self.at += 1;
                self.state = State::Item;
                Ok(Step::Passed)
            }
            (Some(Container::Array), _) if !after_item => self.value(),
            (Some(Container::Table(_)), _) if !after_item => self.key(false),
            _ => Err(syntax(at)),
        }
    }

    /// The state after a complete value.
    fn end_value(&mut self) {
        self.state = if self.open.is_empty() {
            State::StatementEnd
        } else {
            State::ItemEnd
        };
    }

    fn admit_event(&mut self, offset: usize) -> Result<(), Fault> {
        admit(&mut self.events, self.limits.events, 1, |_| offset)
    }

    /// Check the length of a scalar or a segment that is known up to `end`,
    /// where it ends or where its first fault stands.
    fn admit_length(&self, start: usize, end: usize) -> Result<(), Fault> {
        let limit = self.limits.scalar_bytes;
        match excess(limit, end - start) {
            Some(length) => Err(over(Limit::ScalarBytes, limit + 1, start + length)),
            None => Ok(()),
        }
    }

    fn comment(&mut self) -> Result<Step<'a>, Fault> {
        let start = self.at;
        let end = scan::comment(self.text, start);
        self.at = end;
        match self.byte() {
            Some(b'\n' | b'\r') => {}
            None if self.whole => {}
            _ => return Err(syntax(end)),
        }
        self.admit_event(start)?;
        if let State::Statement = self.state {
            self.state = State::StatementEnd;
        }
        let text = scan::slice(self.text, start, end);
        Ok(located(Event::Comment(text), start, end))
    }

    /// A header, or a key with its equals sign.
    fn key(&mut self, header: bool) -> Result<Step<'a>, Fault> {
        let start = self.at;
        let mut array = false;
        if header {
            self.at += 1;
            array = self.byte() == Some(b'[');
            self.at += usize::from(array);
        }
        self.segments.clear();
        self.returned = 0;
        loop {
            self.skip_blank();
            self.segment()?;
            self.skip_blank();
            match self.byte() {
                Some(b'.') => self.at += 1,
                Some(b'=') if !header => break,
                Some(b']') if header => break,
                _ => return Err(syntax(self.at)),
            }
        }
        self.at += 1;
        if array {
            if self.byte() != Some(b']') {
                return Err(syntax(self.at));
            }
            self.at += 1;
        }
        let end = self.at;

        let segments = &self.segments;
        let text = self.text;
        let names = segments.iter().map(|segment| {
            let owned = segment.owned.as_deref();
            owned.unwrap_or_else(|| segment.borrowed(text))
        });
        let defined = if header {
            self.tables.header(names, array)
        } else {
            let table = match self.open.last() {
                Some(Container::Table(mark)) => mark.table(),
                _ => self.tables.current(),
            };
            self.tables.key(table, names)
        };
        let excess_entry = defined.map_err(|index| Fault {
            kind: Kind::Conflict,
            offset: segments[index].start,
        })?;

        // The first event starts with the item, then come the segments, and a
        // header has one event more at its end.
        let total = segments.len() + 1 + usize::from(header);
        let offsets = |index: usize| match index.checked_sub(1) {
            None => start,
            Some(index) => segments.get(index).map_or(end, |segment| segment.start),
        };
        admit(&mut self.events, self.limits.events, total, offsets)?;
        if let Some(entry) = excess_entry {
            return Err(over(
                Limit::RetainedBytes,
                entry.total,
                segments[entry.segment].start,
            ));
        }

        if header {
            self.header_end = Some(end);
            self.state = State::StatementEnd;
            let event = if array {
                Event::ArrayTableHeader
            } else {
                Event::TableHeader
            };
            return Ok(located(event, start, end));
        }
        self.state = State::Value;
        let key_end = segments.last().map_or(end, |segment| segment.end);
        Ok(located(Event::KeyValue, start, key_end))
    }

    fn segment(&mut self) -> Result<(), Fault> {
        let start = self.at;
        let scanned = scan::segment(self.text, start);
        let (Ok(scan::Item { end, .. }) | Err(end)) = scanned;
        self.admit_length(start, end)?;
        let item = scanned.map_err(syntax)?;
        self.segments.push(Segment {
            form: item.kind,
            start,
            end,
            owned: match item.text {
                Some(Cow::Owned(name)) => Some(name),
                Some(Cow::Borrowed(_)) | None => None,
            },
        });
        self.at = end;
        Ok(())
    }

    /// A scalar, or the opening bracket or brace of a value.
    fn value(&mut self) -> Result<Step<'a>, Fault> {
        let start = self.at;
        let table = match self.byte() {
            Some(b'[') => false,
            Some(b'{') => true,
            _ => return self.scalar(),
        };
        let limit = self.limits.depth;
        if self.open.len() as u64 >= limit {
            return Err(over(Limit::Depth, limit + 1, start));
        }
        self.admit_event(start)?;
        self.at += 1;
        self.state = State::Item;
        let (container, event) = if table {
            let mark = self.tables.open_inline();
            (Container::Table(mark), Event::InlineTableStart)
        } else {
            (Container::Array, Event::ArrayStart)
        };
        self.open.push(container);
        Ok(located(event, start, start + 1))
    }

    fn scalar(&mut self) -> Result<Step<'a>, Fault> {
        let start = self.at;
        let quoted = matches!(self.byte(), Some(b'"' | b'\''));
        let scanned = scan::scalar(self.text, start, true);
        let (Ok(scan::Item { end, .. }) | Err(end)) = scanned;
        self.admit_length(start, end)?;
        let item = scanned.map_err(syntax)?;
        self.at = end;
        // A string ends with its delimiter, and what follows it is for the next
        // step. Every other scalar ends because of what follows it.
        if !quoted && !self.can_follow_scalar() {
            return Err(syntax(end));
        }
        let source = scan::slice(self.text, start, end);
        let kind = item.kind;
        if kind == ScalarKind::Integer && !scan::fits_i64(source) {
            return Err(Fault {
                kind: Kind::Range,
                offset: start,
            });
        }
        self.admit_event(start)?;
        self.end_value();
        Ok(Step::Event(Located {
            event: Event::Scalar { kind, source },
            text: item.text,
            start,
            end,
        }))
    }

    /// Whether some document has the current character, or the end of the input,
    /// after a complete scalar.
    fn can_follow_scalar(&self) -> bool {
        match self.byte() {
            None => self.whole,
            Some(b' ' | b'\t' | b'\n' | b'\r' | b'#') => true,
            Some(b',') => !self.open.is_empty(),
            Some(b']') => matches!(self.open.last(), Some(Container::Array)),
            Some(b'}') => matches!(self.open.last(), Some(Container::Table(_))),
            Some(_) => false,
        }
    }
}

/// The line and the column of an offset in `text`.
fn place(text: &str, offset: usize) -> Place {
    count(2 * offset);
    let bytes = text.as_bytes();
    let before = &bytes[..offset];
    let (mut line, mut current) = (0, before);
    for part in before.split(|&byte| byte == b'\n') {
        line += 1;
        current = part;
    }
    // Each character that ends at or before the offset has its next one start
    // there or earlier.
    let started = current.iter().filter(|&&byte| byte & 0xc0 != 0x80).count();
    let inside = usize::from(!text.is_char_boundary(offset));
    Place {
        line,
        column: 1 + started - inside,
    }
}
