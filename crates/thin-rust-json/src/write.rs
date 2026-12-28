// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use super::{Error, Event, Kind, Mode, Options, Reader, read::number};
use alloc::{string::String, vec::Vec};
use core::{fmt::Write as _, ops::Range};

#[derive(Debug)]
struct Frame {
    object: bool,
    empty: bool,
    need_value: bool,
    first: usize,
}

#[derive(Debug)]
struct Member {
    key: String,
    span: Range<usize>,
}

/// Append one validated document to a string. Stop after the first error
/// and discard partial output. Use [`crate::format_into`] for rollback.
#[derive(Debug)]
pub struct Writer<'out, 'opts> {
    out: &'out mut String,
    options: Options<'opts>,
    start: usize,
    started: bool,
    frames: Vec<Frame>,
    members: Vec<Member>,
    work: usize,
    scratch: String,
    hidden: Option<usize>,
}

impl<'out, 'opts> Writer<'out, 'opts> {
    /// Begin one document at the end of the output string.
    #[must_use]
    pub fn new(out: &'out mut String, options: Options<'opts>) -> Self {
        Self {
            start: out.len(),
            out,
            options,
            started: false,
            frames: Vec::new(),
            members: Vec::new(),
            work: 0,
            scratch: String::new(),
            hidden: None,
        }
    }

    /// Supply one encoded value. Exact mode accepts one whole document.
    ///
    /// # Errors
    /// Return the first reader or writer error. Exact mode refuses redaction.
    pub fn raw(&mut self, input: &[u8]) -> Result<(), Error> {
        self.document(Reader::new(input, self.options.limits)?)
    }

    pub(super) fn text(&mut self, input: &str) -> Result<(), Error> {
        self.document(Reader::text(input, self.options.limits)?)
    }

    fn document(&mut self, mut reader: Reader<'_>) -> Result<(), Error> {
        if self.options.mode == Mode::Exact {
            if self.started {
                return Err(self.error(Kind::Exact));
            }
            self.started = true;
            return self.push(reader.exact(self.options)?);
        }
        while let Some(event) = reader.next_event()? {
            self.emit(&event)?;
        }
        Ok(())
    }

    /// Supply a single event, checking number grammar and event order.
    ///
    /// # Errors
    /// Refuse invalid events, exact mode and exhausted limits.
    pub fn event(&mut self, event: &Event<'_>) -> Result<(), Error> {
        if self.options.mode == Mode::Exact {
            return Err(self.error(Kind::Exact));
        }
        if let Event::Number(n) = event {
            let mut at = 0;
            if number(n.as_bytes(), &mut at).is_none() || at != n.len() {
                return Err(self.error(Kind::Syntax));
            }
        }
        self.emit(event)
    }

    /// Complete the document.
    ///
    /// # Errors
    /// Refuse an empty or unfinished document.
    pub fn finish(self) -> Result<(), Error> {
        if self.started && self.frames.is_empty() {
            Ok(())
        } else {
            Err(self.error(Kind::Syntax))
        }
    }

    fn emit(&mut self, event: &Event<'_>) -> Result<(), Error> {
        match event {
            Event::Key(key) => return self.key(key),
            Event::EndObject => return self.close(true),
            Event::EndArray => return self.close(false),
            _ => self.value()?,
        }
        match event {
            Event::BeginArray | Event::BeginObject => {
                if self.frames.len() == self.options.limits.depth {
                    return Err(self.error(Kind::Depth));
                }
                let object = matches!(event, Event::BeginObject);
                self.frames.push(Frame {
                    object,
                    empty: true,
                    need_value: false,
                    first: self.members.len(),
                });
                self.push(if object { "{" } else { "[" })?;
            }
            Event::String(s) => self.quoted(s)?,
            Event::Number(n) => self.push(n)?,
            Event::Null => self.push("null")?,
            Event::Bool(b) => self.push(if *b { "true" } else { "false" })?,
            _ => return Err(self.error(Kind::Syntax)),
        }
        self.end_hidden();
        Ok(())
    }

    fn value(&mut self) -> Result<(), Error> {
        match self.frames.last_mut() {
            None if !self.started => self.started = true,
            Some(top) if top.need_value => top.need_value = false,
            Some(top) if !top.object => {
                let empty = top.empty;
                top.empty = false;
                self.separator(empty)?;
            }
            _ => return Err(self.error(Kind::Syntax)),
        }
        Ok(())
    }

    fn key(&mut self, key: &str) -> Result<(), Error> {
        let Some(top) = self.frames.last_mut() else {
            return Err(self.error(Kind::Syntax));
        };
        if !top.object || top.need_value {
            return Err(self.error(Kind::Syntax));
        }
        let empty = top.empty;
        top.need_value = true;
        top.empty = false;
        if !empty && self.options.mode == Mode::Sorted {
            self.end_member();
        }
        self.separator(empty)?;
        if self.options.mode == Mode::Sorted {
            let bytes = size_of::<Member>() + key.len();
            if bytes > self.options.limits.work - self.work {
                return Err(self.error(Kind::Work));
            }
            self.work += bytes;
            self.members.push(Member {
                key: String::from(key),
                span: self.out.len()..self.out.len(),
            });
        }
        self.quoted(key)?;
        self.push(": ")?;
        if self.hidden.is_none() && self.options.redact.contains(&key) {
            self.push("\"[redacted]\"")?;
            self.hidden = Some(self.frames.len());
        }
        Ok(())
    }

    fn close(&mut self, object: bool) -> Result<(), Error> {
        let Some(frame) = self.frames.pop() else {
            return Err(self.error(Kind::Syntax));
        };
        if frame.object != object || frame.need_value {
            return Err(self.error(Kind::Syntax));
        }
        if !frame.empty {
            if object && self.options.mode == Mode::Sorted {
                self.end_member();
                self.sort(frame.first)?;
            }
            self.separator(true)?;
        }
        self.push(if object { "}" } else { "]" })?;
        self.end_hidden();
        Ok(())
    }

    fn end_hidden(&mut self) {
        if self.hidden == Some(self.frames.len()) {
            self.hidden = None;
        }
    }

    fn end_member(&mut self) {
        if let Some(last) = self.members.last_mut() {
            last.span.end = self.out.len();
        }
    }

    fn sort(&mut self, first: usize) -> Result<(), Error> {
        let start = self.members[first].span.start;
        let fields = &mut self.members[first..];
        let ordered = fields.is_sorted_by(|a, b| a.key <= b.key);
        if !ordered {
            fields.sort_unstable_by(|a, b| a.key.cmp(&b.key));
        }
        if fields.windows(2).any(|pair| pair[0].key == pair[1].key) {
            return Err(self.error(Kind::Duplicate));
        }
        if !ordered && self.hidden.is_none() {
            if self.out.len() - start > self.options.limits.work - self.work {
                return Err(self.error(Kind::Work));
            }
            self.scratch.clear();
            for field in fields {
                if !self.scratch.is_empty() {
                    self.scratch.push_str(",\n");
                    indent(&mut self.scratch, self.frames.len() + 1);
                }
                let Some(part) = self.out.get(field.span.clone()) else {
                    return Err(self.error(Kind::Syntax));
                };
                self.scratch.push_str(part);
            }
            self.out.truncate(start);
            self.out.push_str(&self.scratch);
            self.scratch.clear();
        }
        for field in self.members.drain(first..) {
            self.work -= size_of::<Member>() + field.key.len();
        }
        Ok(())
    }

    fn separator(&mut self, first: bool) -> Result<(), Error> {
        if self.hidden.is_none() {
            self.push(if first { "\n" } else { ",\n" })?;
            self.space(2 * self.frames.len())?;
            indent(self.out, self.frames.len());
        }
        Ok(())
    }

    fn quoted(&mut self, value: &str) -> Result<(), Error> {
        if self.hidden.is_some() {
            return Ok(());
        }
        self.push("\"")?;
        let mut start = 0;
        for (at, byte) in value.bytes().enumerate() {
            let escape = match byte {
                b'"' => "\\\"",
                b'\\' => "\\\\",
                b'\n' => "\\n",
                b'\r' => "\\r",
                b'\t' => "\\t",
                8 => "\\b",
                12 => "\\f",
                0..=31 => "",
                _ => continue,
            };
            self.push(
                value
                    .get(start..at)
                    .ok_or_else(|| self.error(Kind::Syntax))?,
            )?;
            if escape.is_empty() {
                self.space(6)?;
                write!(self.out, "\\u{byte:04x}").map_err(|e| match e {
                    core::fmt::Error => self.error(Kind::Output),
                })?;
            } else {
                self.push(escape)?;
            }
            start = at + 1;
        }
        self.push(value.get(start..).ok_or_else(|| self.error(Kind::Syntax))?)?;
        self.push("\"")
    }

    fn space(&self, bytes: usize) -> Result<(), Error> {
        if bytes > self.options.limits.output - (self.out.len() - self.start) {
            return Err(self.error(Kind::Output));
        }
        Ok(())
    }

    fn push(&mut self, text: &str) -> Result<(), Error> {
        if self.hidden.is_none() {
            self.space(text.len())?;
            self.out.push_str(text);
        }
        Ok(())
    }

    fn error(&self, kind: Kind) -> Error {
        Error {
            kind,
            offset: self.out.len() - self.start,
        }
    }
}

fn indent(out: &mut String, depth: usize) {
    out.extend(core::iter::repeat_n(' ', 2 * depth));
}
