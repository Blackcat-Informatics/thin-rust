// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use super::{
    Error, Event, Fragment, Json, Kind, Mode, Options, Reader,
    read::{State, number, plain_len},
    stack::Stack,
};
use alloc::{string::String, vec::Vec};
use core::{fmt::Write as _, mem, ops::Range};

#[derive(Debug, Default, Clone, Copy)]
struct Frame {
    object: bool,
    empty: bool,
    need_value: bool,
    first: usize,
}

// Preserve the charge of a key descriptor and an output range even
// when the shared key buffer reduces the physical size of a record.
const MEMBER_COST: usize = size_of::<String>() + size_of::<Range<usize>>();

#[derive(Debug)]
struct Member {
    key: Range<usize>,
    span: Range<usize>,
}

/// Reusable storage and output policy for a sequence of independent documents.
/// Use [`Self::default`] for the same layout as [`crate::format_into`]. Capacity
/// survives calls, including refusals. Call [`Self::release`] to free it.
#[derive(Debug, Default)]
pub struct Formatter {
    compact: bool,
    unique: bool,
    frames: Stack<Frame, 8>,
    reader: Stack<State, 16>,
    decoded: String,
    members: Vec<Member>,
    keys: String,
    scratch: String,
}

impl Formatter {
    /// Omit insignificant whitespace. Exact mode refuses this transformation.
    #[must_use]
    pub fn compact(mut self) -> Self {
        self.compact = true;
        self
    }

    /// Reject repeated decoded names without changing member order.
    /// Sorted output always performs this check. Exact mode refuses this option.
    #[must_use]
    pub fn unique_keys(mut self) -> Self {
        self.unique = true;
        self
    }

    /// Bytes reserved on the heap, excluding the destination and allocator overhead.
    #[must_use]
    pub fn retained_bytes(&self) -> usize {
        self.frames.heap_bytes()
            + self.reader.heap_bytes()
            + self.members.capacity() * size_of::<Member>()
            + self.decoded.capacity()
            + self.keys.capacity()
            + self.scratch.capacity()
    }

    /// Drop all reserved storage while keeping the selected output policy.
    pub fn release(&mut self) {
        *self = Self {
            compact: self.compact,
            unique: self.unique,
            ..Self::default()
        };
    }

    /// Append a document. Preserve the original destination text on failure.
    ///
    /// # Errors
    /// Return validation, policy or resource errors from the reader or writer.
    pub fn format_into(
        &mut self,
        value: &(impl Json + ?Sized),
        options: Options<'_>,
        out: &mut String,
    ) -> Result<(), Error> {
        self.write_with(options, out, |writer| value.write_json(writer))
    }

    /// Append one compact JSON Lines record including the terminating LF.
    /// Preserve the selected layout for later calls. Roll back on failure.
    ///
    /// # Errors
    /// Refuse exact mode, invalid documents and exhausted limits. The LF
    /// counts toward the output budget.
    pub fn format_line(
        &mut self,
        value: &(impl Json + ?Sized),
        options: Options<'_>,
        out: &mut String,
    ) -> Result<(), Error> {
        self.transaction(options, out, true, |writer| value.write_json(writer))
    }

    /// Append one generated document. Write events in order and propagate
    /// each error from the closure. Restore the original text on error.
    ///
    /// # Errors
    /// Return the first closure error or a syntax error for an incomplete value.
    pub fn write_with(
        &mut self,
        options: Options<'_>,
        out: &mut String,
        emit: impl FnOnce(&mut Writer<'_, '_>) -> Result<(), Error>,
    ) -> Result<(), Error> {
        self.transaction(options, out, false, emit)
    }

    fn transaction(
        &mut self,
        options: Options<'_>,
        out: &mut String,
        line: bool,
        emit: impl FnOnce(&mut Writer<'_, '_>) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let start = out.len();
        let compact = self.compact;
        let mut writer = Writer::begin(out, options, mem::take(self));
        writer.buffers.compact |= line;
        writer.transactional = true;
        let result = emit(&mut writer).and_then(|()| {
            writer.complete()?;
            if line {
                writer.push("\n")?;
            }
            Ok(())
        });
        *self = writer.buffers;
        self.compact = compact;
        self.frames.clear();
        self.members.clear();
        self.keys.clear();
        self.decoded.clear();
        self.scratch.clear();
        if result.is_err() {
            out.truncate(start);
        }
        result
    }
}

#[derive(Debug, Clone, Copy)]
enum StringKind {
    Key,
    Value,
}

/// Append one validated document to a string. Stop after the first error
/// and discard partial output. Use [`crate::format_into`] for rollback.
#[derive(Debug)]
pub struct Writer<'out, 'opts> {
    out: &'out mut String,
    options: Options<'opts>,
    start: usize,
    drained: usize,
    open_objects: usize,
    transactional: bool,
    fragment: Option<StringKind>,
    started: bool,
    buffers: Formatter,
    work: usize,
    hidden: Option<usize>,
}

impl<'out, 'opts> Writer<'out, 'opts> {
    /// Begin one document at the end of the output string.
    #[must_use]
    pub fn new(out: &'out mut String, options: Options<'opts>) -> Self {
        Self::begin(out, options, Formatter::default())
    }

    fn begin(out: &'out mut String, options: Options<'opts>, buffers: Formatter) -> Self {
        Self {
            start: out.len(),
            drained: 0,
            open_objects: 0,
            transactional: false,
            fragment: None,
            out,
            options,
            buffers,
            started: false,
            work: 0,
            hidden: None,
        }
    }

    /// Start compact output with no insignificant whitespace.
    /// Exact mode refuses this layout.
    #[must_use]
    pub fn compact(out: &'out mut String, options: Options<'opts>) -> Self {
        Self::begin(out, options, Formatter::default().compact())
    }

    /// Bytes produced since construction, including drained output.
    #[must_use]
    pub fn written(&self) -> usize {
        self.drained + (self.out.len() - self.start)
    }

    /// Pass the pending document bytes to a sink, then reuse the buffer.
    /// The original destination prefix stays in place. Output limits remain
    /// cumulative. Earlier chunks cannot be recalled on a later failure.
    ///
    /// # Errors
    /// Return the sink error and keep pending bytes for inspection or retry.
    /// A retry presents the entire chunk. Account for any partial sink write.
    /// A transactional formatter holds all bytes until the call returns.
    /// Sorted output waits for the outermost open object to close.
    pub fn drain<E>(&mut self, send: impl FnOnce(&str) -> Result<(), E>) -> Result<(), E> {
        if self.transactional
            || self.out.len() == self.start
            || (self.options.mode == Mode::Sorted && self.open_objects != 0)
        {
            return Ok(());
        }
        if let Some(text) = self.out.get(self.start..) {
            send(text)?;
            self.drained += text.len();
            self.out.truncate(self.start);
        }
        Ok(())
    }

    /// Supply one encoded value. Exact mode accepts one whole document.
    ///
    /// # Errors
    /// Return the first reader or writer error. Exact mode refuses redaction.
    pub fn raw(&mut self, input: &[u8]) -> Result<(), Error> {
        self.document(Reader::new(input, self.options.limits)?)
    }

    /// Insert one encoded JSON value from already validated UTF-8.
    ///
    /// # Errors
    /// Refuse invalid JSON, incompatible options or a resource limit.
    pub fn text(&mut self, input: &str) -> Result<(), Error> {
        self.document(Reader::text(input, self.options.limits)?)
    }

    fn document(&mut self, mut reader: Reader<'_>) -> Result<(), Error> {
        mem::swap(&mut reader.grammar.stack, &mut self.buffers.reader);
        let mut decoded = mem::take(&mut self.buffers.decoded);
        let result = self.copy_document(&mut reader, &mut decoded);
        self.buffers.decoded = decoded;
        reader.grammar.stack.clear();
        self.buffers.reader = reader.grammar.stack;
        result
    }

    fn copy_document(
        &mut self,
        reader: &mut Reader<'_>,
        decoded: &mut String,
    ) -> Result<(), Error> {
        if self.options.mode == Mode::Exact {
            if self.started || self.buffers.compact || self.buffers.unique {
                return Err(self.error(Kind::Exact));
            }
            self.started = true;
            return self.push(reader.exact(self.options)?);
        }
        while let Some(event) = reader.next_event_into(decoded)? {
            // Only the reader knows that the wire string contained no escapes.
            // A borrowed public event or borrowed decode buffer can need quoting.
            self.emit(&event, reader.plain)?;
        }
        Ok(())
    }

    /// Write a decoded member name, escaping it as required.
    ///
    /// # Errors
    /// Refuse an invalid position, exact mode or an exhausted resource.
    pub fn key(&mut self, name: &str) -> Result<(), Error> {
        self.event(&Event::Key(name.into()))
    }

    /// Write plain text as a JSON string value, including the enclosing quotes.
    ///
    /// # Errors
    /// Refuse an invalid position, exact mode or an exhausted resource.
    pub fn string(&mut self, text: &str) -> Result<(), Error> {
        self.event(&Event::String(text.into()))
    }

    /// Write one number without changing its spelling.
    ///
    /// # Errors
    /// Refuse invalid JSON number syntax, an invalid position, exact mode
    /// or an exhausted resource.
    pub fn number(&mut self, text: &str) -> Result<(), Error> {
        self.event(&Event::Number(text))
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
        self.emit(event, false)
    }

    /// Write one event or decoded string part. Use [`Self::drain`] between
    /// parts to bound output storage. A key or value must end before any
    /// other event. To sort, reject duplicates or redact, send whole keys
    /// with [`Self::key`]. Values can still arrive in parts.
    ///
    /// # Errors
    /// Refuse invalid order, exact mode, exhausted limits or fragmented
    /// keys under a policy requiring complete names ([`Kind::Fragment`]).
    pub fn fragment(&mut self, part: &Fragment<'_>) -> Result<(), Error> {
        if self.options.mode == Mode::Exact {
            return Err(self.error(Kind::Exact));
        }
        match (self.fragment, part) {
            (None, Fragment::Event(event)) => self.event(event),
            (None, Fragment::BeginKey) => {
                if self.index_keys() || !self.options.redact.is_empty() {
                    return Err(self.error(Kind::Fragment));
                }
                self.start_key()?;
                self.fragment = Some(StringKind::Key);
                self.push("\"")
            }
            (None, Fragment::BeginString) => {
                self.value()?;
                self.fragment = Some(StringKind::Value);
                self.push("\"")
            }
            (Some(_), Fragment::Text(text)) => self.quoted_body(text),
            (Some(kind), Fragment::EndString) => {
                self.push("\"")?;
                self.fragment = None;
                match kind {
                    StringKind::Key => self.colon(),
                    StringKind::Value => {
                        self.end_hidden();
                        Ok(())
                    }
                }
            }
            _ => Err(self.error(Kind::Syntax)),
        }
    }

    /// Complete the document.
    ///
    /// # Errors
    /// Refuse an empty or unfinished document.
    pub fn finish(self) -> Result<(), Error> {
        self.complete()
    }

    fn complete(&self) -> Result<(), Error> {
        if self.started && self.buffers.frames.is_empty() && self.fragment.is_none() {
            Ok(())
        } else {
            Err(self.error(Kind::Syntax))
        }
    }

    #[inline]
    fn emit(&mut self, event: &Event<'_>, plain: bool) -> Result<(), Error> {
        if self.fragment.is_some() {
            return Err(self.error(Kind::Syntax));
        }
        match event {
            Event::Key(key) => return self.write_key(key, plain),
            Event::EndObject => return self.close(true),
            Event::EndArray => return self.close(false),
            _ => self.value()?,
        }
        match event {
            Event::BeginArray | Event::BeginObject => {
                if self.buffers.frames.len() == self.options.limits.depth {
                    return Err(self.error(Kind::Depth));
                }
                let object = matches!(event, Event::BeginObject);
                self.buffers
                    .frames
                    .push(Frame {
                        object,
                        empty: true,
                        need_value: false,
                        first: self.buffers.members.len(),
                    })
                    .map_err(|_allocation| self.error(Kind::Allocation))?;
                self.open_objects += usize::from(object);
                self.push(if object { "{" } else { "[" })?;
            }
            Event::String(s) => self.quoted(s, plain)?,
            Event::Number(n) => self.push(n)?,
            Event::Null => self.push("null")?,
            Event::Bool(b) => self.push(if *b { "true" } else { "false" })?,
            _ => return Err(self.error(Kind::Syntax)),
        }
        self.end_hidden();
        Ok(())
    }

    #[inline]
    fn value(&mut self) -> Result<(), Error> {
        match self.buffers.frames.last_mut() {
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

    fn index_keys(&self) -> bool {
        self.options.mode == Mode::Sorted || self.buffers.unique
    }

    fn start_key(&mut self) -> Result<(), Error> {
        let Some(top) = self.buffers.frames.last_mut() else {
            return Err(self.error(Kind::Syntax));
        };
        if !top.object || top.need_value {
            return Err(self.error(Kind::Syntax));
        }
        let empty = top.empty;
        top.need_value = true;
        top.empty = false;
        if !empty && self.index_keys() {
            self.end_member();
        }
        self.separator(empty)
    }

    fn colon(&mut self) -> Result<(), Error> {
        self.push(if self.buffers.compact { ":" } else { ": " })
    }

    fn write_key(&mut self, key: &str, plain: bool) -> Result<(), Error> {
        self.start_key()?;
        if self.index_keys() {
            let bytes = MEMBER_COST + key.len();
            if bytes > self.options.limits.work - self.work {
                return Err(self.error(Kind::Work));
            }
            self.work += bytes;
            self.buffers
                .members
                .try_reserve(1)
                .map_err(|_allocation| self.error(Kind::Allocation))?;
            self.buffers
                .keys
                .try_reserve(key.len())
                .map_err(|_allocation| self.error(Kind::Allocation))?;
            let start = self.buffers.keys.len();
            self.buffers.keys.push_str(key);
            self.buffers.members.push(Member {
                key: start..self.buffers.keys.len(),
                span: self.out.len()..self.out.len(),
            });
        }
        self.quoted(key, plain)?;
        self.colon()?;
        if self.hidden.is_none() && self.options.redact.contains(&key) {
            self.push("\"[redacted]\"")?;
            self.hidden = Some(self.buffers.frames.len());
        }
        Ok(())
    }

    fn close(&mut self, object: bool) -> Result<(), Error> {
        let Some(frame) = self.buffers.frames.pop() else {
            return Err(self.error(Kind::Syntax));
        };
        if frame.object != object || frame.need_value {
            return Err(self.error(Kind::Syntax));
        }
        self.open_objects -= usize::from(object);
        if !frame.empty {
            if object && self.index_keys() {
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
        if self.hidden == Some(self.buffers.frames.len()) {
            self.hidden = None;
        }
    }

    fn end_member(&mut self) {
        if let Some(last) = self.buffers.members.last_mut() {
            last.span.end = self.out.len();
        }
    }

    fn sort(&mut self, first: usize) -> Result<(), Error> {
        let start = self.buffers.members[first].span.start;
        // Save the input offset before sorting changes the first member.
        let saved = self.buffers.members[first].key.start;
        let keys = self.buffers.keys.as_bytes();
        let fields = &mut self.buffers.members[first..];
        let ordered = fields.is_sorted_by(|a, b| keys[a.key.clone()] <= keys[b.key.clone()]);
        if !ordered {
            fields.sort_unstable_by(|a, b| keys[a.key.clone()].cmp(&keys[b.key.clone()]));
        }
        if fields
            .windows(2)
            .any(|pair| keys[pair[0].key.clone()] == keys[pair[1].key.clone()])
        {
            return Err(self.error(Kind::Duplicate));
        }
        if !ordered && self.hidden.is_none() && self.options.mode == Mode::Sorted {
            if self.out.len() - start > self.options.limits.work - self.work {
                return Err(self.error(Kind::Work));
            }
            self.buffers.scratch.clear();
            let size = self.out.len() - start;
            if self.buffers.scratch.try_reserve_exact(size).is_err() {
                return Err(self.error(Kind::Allocation));
            }
            for field in fields {
                if !self.buffers.scratch.is_empty() {
                    if self.buffers.compact {
                        self.buffers.scratch.push(',');
                    } else {
                        self.buffers.scratch.push_str(",\n");
                        indent(&mut self.buffers.scratch, self.buffers.frames.len() + 1);
                    }
                }
                let Some(part) = self.out.get(field.span.clone()) else {
                    return Err(self.error(Kind::Syntax));
                };
                self.buffers.scratch.push_str(part);
            }
            debug_assert_eq!(self.buffers.scratch.len(), size);
            self.out.truncate(start);
            self.out.push_str(&self.buffers.scratch);
            self.buffers.scratch.clear();
        }
        self.work -=
            (self.buffers.members.len() - first) * MEMBER_COST + (self.buffers.keys.len() - saved);
        self.buffers.members.truncate(first);
        self.buffers.keys.truncate(saved);
        Ok(())
    }

    #[inline]
    fn separator(&mut self, first: bool) -> Result<(), Error> {
        if self.buffers.compact {
            return if first { Ok(()) } else { self.push(",") };
        }
        if self.hidden.is_none() {
            self.push(if first { "\n" } else { ",\n" })?;
            self.space(2 * self.buffers.frames.len())?;
            indent(self.out, self.buffers.frames.len());
        }
        Ok(())
    }

    #[inline]
    fn quoted(&mut self, value: &str, plain: bool) -> Result<(), Error> {
        if self.hidden.is_some() {
            return Ok(());
        }
        if plain && value.len() + 2 <= self.options.limits.output - self.written() {
            self.space(value.len() + 2)?;
            self.out.push('"');
            self.out.push_str(value);
            self.out.push('"');
            return Ok(());
        }
        self.push("\"")?;
        if plain {
            self.push(value)?;
            return self.push("\"");
        }
        self.quoted_body(value)?;
        self.push("\"")
    }

    fn quoted_body(&mut self, value: &str) -> Result<(), Error> {
        if self.hidden.is_some() {
            return Ok(());
        }
        let mut start = 0;
        while start < value.len() {
            let at = start + plain_len(&value.as_bytes()[start..]);
            if at == value.len() {
                break;
            }
            let byte = value.as_bytes()[at];
            let escape = match byte {
                b'"' => "\\\"",
                b'\\' => "\\\\",
                b'\n' => "\\n",
                b'\r' => "\\r",
                b'\t' => "\\t",
                8 => "\\b",
                12 => "\\f",
                0..=31 => "",
                _ => return Err(self.error(Kind::Syntax)),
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
        self.push(value.get(start..).ok_or_else(|| self.error(Kind::Syntax))?)
    }

    #[inline]
    fn space(&mut self, bytes: usize) -> Result<(), Error> {
        if bytes > self.options.limits.output - self.written() {
            return Err(self.error(Kind::Output));
        }
        if bytes > self.out.capacity() - self.out.len() {
            self.out
                .try_reserve(bytes)
                .map_err(|_allocation| self.error(Kind::Allocation))?;
        }
        Ok(())
    }

    #[inline]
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
            offset: self.written(),
        }
    }
}

fn indent(out: &mut String, depth: usize) {
    const SPACES: &str = "                                ";
    for _ in 0..depth / 16 {
        out.push_str(SPACES);
    }
    if let Some(tail) = SPACES.get(..2 * (depth % 16)) {
        out.push_str(tail);
    }
}
