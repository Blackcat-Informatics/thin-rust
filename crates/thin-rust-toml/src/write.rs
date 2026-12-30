// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use crate::tables::{Excess, Mark, Tables};
use crate::work::count;
use crate::{Event, Kind, Limit, ScalarKind, WriteError, scan};
use alloc::{borrow::Cow, string::String, vec::Vec};

/// The limits of a [`Writer`]. A count equal to its limit is accepted.
/// The type has no `Default`, so a caller states each field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WriteLimits {
    /// Arrays and inline tables open at the same time. Headers and dotted keys
    /// do not count.
    pub depth: u64,
    /// Events of the document.
    pub events: u64,
    /// For each name that the document defines, the bytes of the decoded name
    /// plus 16, as for a [`Reader`](crate::Reader).
    pub retained_bytes: u64,
    /// Bytes that this writer appends.
    pub output_bytes: u64,
}

/// Write events as one TOML document in a fixed layout.
///
/// The writer appends to a string of the caller. It accepts an event only where
/// the order of events on [`Event`] allows it and only with a complete valid
/// spelling, and it applies the rules on keys and tables that a
/// [`Reader`](crate::Reader) applies. A refused event writes nothing, and what
/// was written before it is not a complete document.
///
/// ```
/// use thin_rust_toml::{Event, Form, ScalarKind, WriteLimits, Writer};
///
/// let limits = WriteLimits { depth: 4, events: 100, retained_bytes: 1024, output_bytes: 1024 };
/// let mut out = String::new();
/// let mut writer = Writer::new(&mut out, limits);
/// writer.event(Event::KeyValue)?;
/// writer.event(Event::KeySegment { form: Form::Bare, source: "ports" })?;
/// writer.event(Event::ArrayStart)?;
/// writer.event(Event::Scalar { kind: ScalarKind::Integer, source: "80" })?;
/// writer.event(Event::Scalar { kind: ScalarKind::Integer, source: "443" })?;
/// writer.event(Event::ArrayEnd)?;
/// writer.finish()?;
/// assert_eq!(out, "ports = [80, 443]\n");
/// # Ok::<(), thin_rust_toml::WriteError>(())
/// ```
#[derive(Debug)]
pub struct Writer<'o> {
    out: &'o mut String,
    limits: WriteLimits,
    state: State,
    open: Vec<Container>,
    tables: Tables,
    /// The decoded names of the current header or key, and where each ends.
    names: String,
    name_ends: Vec<usize>,
    events: u64,
    written: u64,
    failure: Option<WriteError>,
}

/// Storage that a writer uses for its names and open containers. A writer that takes
/// it with [`Writer::new_in`] and gives it back with [`Writer::finish_into`] reuses
/// that storage for the next document.
#[derive(Debug, Default)]
pub struct WriteScratch {
    open: Vec<Container>,
    tables: Tables,
    names: String,
    name_ends: Vec<usize>,
}

impl WriteScratch {
    /// Empty storage. The first document that uses it allocates.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The bytes of capacity that the storage holds, whether in use or not.
    #[must_use]
    pub fn capacity_bytes(&self) -> usize {
        self.tables.capacity_bytes()
            + self.open.capacity() * core::mem::size_of::<Container>()
            + self.names.capacity()
            + self.name_ends.capacity() * core::mem::size_of::<usize>()
    }

    /// Gives back the capacity that the next document may not need.
    pub fn release_capacity(&mut self) {
        self.tables.release_capacity();
        self.open = Vec::new();
        self.names = String::new();
        self.name_ends = Vec::new();
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    /// Between statements.
    Statement,
    /// In a header.
    Header { array: bool },
    /// In the key of a pair, before its value.
    Key,
    /// Between the parts of the innermost container.
    Container,
}

#[derive(Debug)]
struct Container {
    /// The state of the tables before an inline table. An array has none.
    table: Option<Mark>,
    /// An item or a pair has begun in this container.
    filled: bool,
    /// The last part of this container is a comment. Its newline is the last
    /// byte, and a comma stands before it if an item does.
    commented: bool,
}

/// What an event writes: `before`, the source text of the event and `after`.
#[derive(Clone, Copy)]
struct Layout<'e> {
    before: &'static str,
    text: &'e str,
    after: &'static str,
}

impl<'o> Writer<'o> {
    /// Append one document to `out` under `limits`.
    #[must_use]
    pub fn new(out: &'o mut String, limits: WriteLimits) -> Self {
        Self::new_in(out, limits, WriteScratch::new())
    }

    /// Append one document to `out` under `limits`, in the storage of `scratch`.
    /// The names of an earlier document in it are forgotten.
    #[must_use]
    pub fn new_in(out: &'o mut String, limits: WriteLimits, scratch: WriteScratch) -> Self {
        let mut tables = scratch.tables;
        tables.reset(limits.retained_bytes);
        let mut open = scratch.open;
        open.clear();
        let mut names = scratch.names;
        names.clear();
        let mut name_ends = scratch.name_ends;
        name_ends.clear();
        Self {
            out,
            limits,
            state: State::Statement,
            open,
            tables,
            names,
            name_ends,
            events: 0,
            written: 0,
            failure: None,
        }
    }

    /// Write one event.
    ///
    /// # Errors
    ///
    /// The first refusal, which each later call gives again. A conflict and the
    /// limit `retained_bytes` come at the event that completes a key: the end of
    /// a header, or the first event of a value.
    ///
    /// The source text is checked before the limits. A refused event thus costs
    /// work in proportion to its text, although it writes nothing.
    pub fn event(&mut self, event: Event<'_>) -> Result<(), WriteError> {
        if let Some(failure) = self.failure {
            return Err(failure);
        }
        count(1);
        match self.accept(event) {
            Ok(()) => {
                self.events += 1;
                Ok(())
            }
            Err(kind) => {
                let failure = WriteError {
                    kind,
                    index: self.events,
                };
                self.failure = Some(failure);
                Err(failure)
            }
        }
    }

    /// End the document. A document without events is empty and complete.
    ///
    /// # Errors
    ///
    /// The refusal of an earlier event, or [`Kind::Incomplete`] inside a
    /// statement.
    pub fn finish(self) -> Result<(), WriteError> {
        self.finish_into().0
    }

    /// Like [`finish`](Self::finish), and also gives back the storage of this writer
    /// for the next document. The storage comes back whether or not the document
    /// is complete.
    pub fn finish_into(self) -> (Result<(), WriteError>, WriteScratch) {
        let result = match (self.failure, self.state) {
            (Some(failure), _) => Err(failure),
            (None, State::Statement) => Ok(()),
            (None, _) => Err(WriteError {
                kind: Kind::Incomplete,
                index: self.events,
            }),
        };
        let mut open = self.open;
        open.clear();
        let mut name_ends = self.name_ends;
        name_ends.clear();
        let mut names = self.names;
        names.clear();
        (
            result,
            WriteScratch {
                open,
                tables: self.tables,
                names,
                name_ends,
            },
        )
    }

    fn accept(&mut self, event: Event<'_>) -> Result<(), Kind> {
        if !self.is_expected(event) {
            return Err(Kind::Syntax);
        }
        let name = check_text(event)?;
        let entry = self.define(event)?;
        self.check_depth(event)?;
        if self.events >= self.limits.events {
            return Err(over(Limit::Events, self.limits.events + 1));
        }
        if let Some(Excess { total, .. }) = entry {
            return Err(over(Limit::RetainedBytes, total));
        }
        let Layout {
            before,
            text,
            after,
        } = self.layout(event);
        let length = before.len() + text.len() + after.len();
        let written = self.written + length as u64;
        if written > self.limits.output_bytes {
            return Err(over(Limit::OutputBytes, written));
        }
        count(length);
        self.written = written;
        for part in [before, text, after] {
            self.out.push_str(part);
        }
        if let Some(name) = name {
            count(name.len());
            self.names.push_str(&name);
            self.name_ends.push(self.names.len());
        }
        self.advance(event);
        Ok(())
    }

    /// Whether the order of events allows this one.
    fn is_expected(&self, event: Event<'_>) -> bool {
        let named = !self.name_ends.is_empty();
        // Whether the innermost container is an inline table, between its parts.
        let inside = match self.state {
            State::Container => self.open.last().map(|open| open.table.is_some()),
            _ => None,
        };
        match event {
            Event::Comment(_) => self.state == State::Statement || inside.is_some(),
            Event::TableHeader | Event::ArrayTableHeader => self.state == State::Statement,
            Event::HeaderEnd => matches!(self.state, State::Header { .. }) && named,
            Event::KeyValue => self.state == State::Statement || inside == Some(true),
            Event::KeySegment { .. } => matches!(self.state, State::Header { .. } | State::Key),
            Event::ArrayStart | Event::InlineTableStart | Event::Scalar { .. } => {
                (self.state == State::Key && named) || inside == Some(false)
            }
            Event::ArrayEnd => inside == Some(false),
            Event::InlineTableEnd => inside == Some(true),
        }
    }

    /// Define the name of a header or a key at the event that completes it.
    fn define(&mut self, event: Event<'_>) -> Result<Option<Excess>, Kind> {
        let mut start = 0;
        let names = self.name_ends.iter().map(|&end| {
            let name = scan::slice(&self.names, start, end);
            start = end;
            name
        });
        let defined = match (event, self.state) {
            (Event::HeaderEnd, State::Header { array }) => self.tables.header(names, array),
            (Event::ArrayStart | Event::InlineTableStart | Event::Scalar { .. }, State::Key) => {
                let table = self.open.last().and_then(|open| open.table);
                let table = table.map_or(self.tables.current(), Mark::table);
                self.tables.key(table, names)
            }
            _ => return Ok(None),
        };
        defined.map_err(|_segment| Kind::Conflict)
    }

    fn check_depth(&self, event: Event<'_>) -> Result<(), Kind> {
        let limit = self.limits.depth;
        match event {
            Event::ArrayStart | Event::InlineTableStart if self.open.len() as u64 >= limit => {
                Err(over(Limit::Depth, limit + 1))
            }
            _ => Ok(()),
        }
    }

    fn layout<'e>(&self, event: Event<'e>) -> Layout<'e> {
        let layout = |before, text, after| Layout {
            before,
            text,
            after,
        };
        // A bracket that closes the only open container ends a statement.
        let closing = if self.open.len() == 1 { "\n" } else { "" };
        match event {
            Event::TableHeader => layout("", "[", ""),
            Event::ArrayTableHeader => layout("", "[[", ""),
            Event::HeaderEnd if self.state == (State::Header { array: true }) => {
                layout("", "]]", "\n")
            }
            Event::HeaderEnd => layout("", "]", "\n"),
            Event::KeyValue => layout(self.separator(" "), "", ""),
            Event::KeySegment { source, .. } => {
                let dot = if self.name_ends.is_empty() { "" } else { "." };
                layout(dot, source, "")
            }
            Event::ArrayStart => layout(self.before_value(), "[", ""),
            Event::InlineTableStart => layout(self.before_value(), "{", ""),
            Event::Scalar { source, .. } => {
                let after = if self.open.is_empty() { "\n" } else { "" };
                layout(self.before_value(), source, after)
            }
            Event::ArrayEnd => layout("", "]", closing),
            Event::InlineTableEnd => match self.open.last() {
                Some(open) if open.filled && !open.commented => layout(" ", "}", closing),
                _ => layout("", "}", closing),
            },
            Event::Comment(source) => {
                let before = match self.open.last() {
                    None => "",
                    Some(open) if open.commented => "",
                    Some(open) if open.filled => ", ",
                    Some(_) => " ",
                };
                layout(before, source, "\n")
            }
        }
    }

    fn before_value(&self) -> &'static str {
        if self.state == State::Key {
            " = "
        } else {
            self.separator("")
        }
    }

    /// What stands before an item or a pair. `first` is for the first one of a
    /// container.
    fn separator(&self, first: &'static str) -> &'static str {
        match self.open.last() {
            None => "",
            Some(open) if open.commented => "",
            Some(open) if open.filled => ", ",
            Some(_) => first,
        }
    }

    fn advance(&mut self, event: Event<'_>) {
        let item = self.state == State::Container
            && matches!(
                event,
                Event::KeyValue
                    | Event::Scalar { .. }
                    | Event::ArrayStart
                    | Event::InlineTableStart
            );
        if let Some(open) = self.open.last_mut() {
            if item {
                open.filled = true;
                open.commented = false;
            } else if let Event::Comment(_) = event {
                open.commented = true;
            }
        }
        match event {
            Event::TableHeader | Event::ArrayTableHeader | Event::KeyValue => {
                self.names.clear();
                self.name_ends.clear();
                self.state = match event {
                    Event::TableHeader => State::Header { array: false },
                    Event::ArrayTableHeader => State::Header { array: true },
                    _ => State::Key,
                };
            }
            Event::HeaderEnd => self.state = State::Statement,
            Event::ArrayStart | Event::InlineTableStart => {
                let table = (event == Event::InlineTableStart).then(|| self.tables.open_inline());
                self.open.push(Container {
                    table,
                    filled: false,
                    commented: false,
                });
                self.state = State::Container;
            }
            Event::ArrayEnd | Event::InlineTableEnd => {
                if let Some(mark) = self.open.pop().and_then(|open| open.table) {
                    self.tables.close_inline(mark);
                }
                self.end_value();
            }
            Event::Scalar { .. } => self.end_value(),
            Event::KeySegment { .. } | Event::Comment(_) => {}
        }
    }

    fn end_value(&mut self) {
        self.state = if self.open.is_empty() {
            State::Statement
        } else {
            State::Container
        };
    }
}

const fn over(limit: Limit, attempted: u64) -> Kind {
    Kind::Limit { limit, attempted }
}

/// Check the source text of an event, and decode the name of a segment.
fn check_text(event: Event<'_>) -> Result<Option<Cow<'_, str>>, Kind> {
    let (Event::Comment(source) | Event::KeySegment { source, .. } | Event::Scalar { source, .. }) =
        event
    else {
        return Ok(None);
    };
    if scan::admissible(source.as_bytes()).len() != source.len() {
        return Err(Kind::Syntax);
    }
    let mut name = None;
    let valid = match event {
        Event::KeySegment { form, .. } => {
            let item = scan::segment(source, 0).map_err(|_offset| Kind::Syntax)?;
            name = item.text;
            item.kind == form && item.end == source.len()
        }
        Event::Scalar { kind, .. } => {
            let item = scan::scalar(source, 0, false).map_err(|_offset| Kind::Syntax)?;
            item.kind == kind && item.end == source.len()
        }
        _ => source.starts_with('#') && scan::comment(source, 0) == source.len(),
    };
    if !valid {
        return Err(Kind::Syntax);
    }
    match event {
        Event::Scalar {
            kind: ScalarKind::Integer,
            ..
        } if !scan::fits_i64(source) => Err(Kind::Range),
        _ => Ok(name),
    }
}
