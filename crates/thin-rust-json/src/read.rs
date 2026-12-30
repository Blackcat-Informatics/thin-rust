// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use super::stack::Stack;
use super::string::{AccountedError, unescape_with_memory};
use super::{Error, Event, Kind, Limits, Options};
use alloc::{borrow::Cow, string::String};
use core::ops::Range;
use thin_rust_allocation::{Admission, Memory};

/// Validate one complete encoded document and borrow its original text.
/// Input, depth and decoded escape limits apply. No output is produced.
///
/// # Errors
/// Return the first input, encoding, grammar or resource error.
pub fn validate(input: &[u8], limits: Limits) -> Result<&str, Error> {
    let r = Reader::new(input, limits)?;
    let source = r.source;
    r.finish()?;
    Ok(source)
}

/// Validate one complete UTF-8 document without repeating UTF-8 validation.
///
/// # Errors
/// Return the first input, grammar or resource error. The output limit is unused.
pub fn validate_str(input: &str, limits: Limits) -> Result<&str, Error> {
    Reader::text(input, limits)?.finish()?;
    Ok(input)
}

pub(super) enum Decode<'s, 'slot> {
    Own,
    Slot(&'slot mut String),
    Reuse(&'s mut String),
    Skip,
    /// Check each escape's spelling and borrow the body as written.
    Raw,
}

#[derive(Debug, Clone, Copy, Default)]
pub(super) enum State {
    #[default]
    Array,
    Object,
    Colon,
    ArrayValue,
    ObjectValue,
    Key,
    AfterArray,
    AfterObject,
}

// Both input forms commit a transition once per token, independently of
// whether its text is contiguous, split across buffers or delivered in parts.
#[derive(Debug, Default)]
pub(super) struct Grammar {
    started: bool,
    pub(super) stack: Stack<State, 16>,
}

impl Grammar {
    #[inline]
    pub(super) fn separator(&mut self, byte: u8, offset: usize) -> Result<(), Error> {
        let syntax = Error {
            kind: Kind::Syntax,
            offset,
        };
        let top = self.stack.last_mut().ok_or(syntax)?;
        *top = match (*top, byte) {
            (State::Colon, b':') => State::ObjectValue,
            (State::AfterObject, b',') => State::Key,
            (State::AfterArray, b',') => State::ArrayValue,
            _ => return Err(syntax),
        };
        Ok(())
    }

    // Return true only when this token names an object member.
    #[inline]
    pub(super) fn begin(&mut self, byte: u8, offset: usize, depth: usize) -> Result<bool, Error> {
        let error = |kind| Error { kind, offset };
        match self.stack.last_mut() {
            None if !self.started => self.started = true,
            Some(State::Array | State::AfterArray) if byte == b']' => {
                self.stack.pop();
                return Ok(false);
            }
            Some(State::Object | State::AfterObject) if byte == b'}' => {
                self.stack.pop();
                return Ok(false);
            }
            Some(state @ (State::Object | State::Key)) if byte == b'"' => {
                *state = State::Colon;
                return Ok(true);
            }
            Some(state @ (State::Array | State::ArrayValue)) => *state = State::AfterArray,
            Some(state @ State::ObjectValue) => *state = State::AfterObject,
            _ => return Err(error(Kind::Syntax)),
        }
        match byte {
            b'}' | b']' => return Err(error(Kind::Syntax)),
            b'{' | b'[' => {
                if self.stack.len() == depth {
                    return Err(error(Kind::Depth));
                }
                let state = if byte == b'{' {
                    State::Object
                } else {
                    State::Array
                };
                self.stack
                    .push(state)
                    .map_err(|_allocation| error(Kind::Allocation))?;
            }
            _ => (),
        }
        Ok(false)
    }

    pub(super) fn complete(&self) -> bool {
        self.started && self.stack.is_empty()
    }
}

/// One event with the byte range of its token in the input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Located<'a> {
    /// The event, with the same text and number spelling as [`Reader::next_event`].
    pub event: Event<'a>,
    /// Zero-based offset of the token's first byte.
    pub start: usize,
    /// Zero-based offset one past the token's last byte.
    pub end: usize,
}

/// The body of a string token between its quotation marks, as written.
///
/// Its escapes are checked for spelling and not decoded. A body with no escape
/// is verified text borrowed from the source. Any other body is decoded only
/// by [`Self::decode_with_memory`], which charges the caller's account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawText<'a> {
    body: &'a str,
    start: usize,
}

impl<'a> RawText<'a> {
    /// The body as written, with its escapes undecoded.
    #[must_use]
    pub const fn as_written(&self) -> &'a str {
        self.body
    }

    /// The byte offset in the source of the body's first byte, which follows
    /// the opening quotation mark.
    #[must_use]
    pub const fn start(&self) -> usize {
        self.start
    }

    /// The body as verified text when it has no escape, else `None`.
    #[must_use]
    pub fn plain(&self) -> Option<&'a str> {
        (plain_len(self.body.as_bytes()) == self.body.len()).then_some(self.body)
    }

    /// Decodes the body as [`crate::unescape_with_memory`] does, admitting
    /// storage on `memory` before the text grows.
    ///
    /// # Errors
    ///
    /// Returns the refusals of [`crate::unescape_with_memory`]. Each offset
    /// counts from the start of the source, not of the body.
    pub fn decode_with_memory<S: Admission + ?Sized>(
        &self,
        memory: &mut Memory<'_, S>,
    ) -> Result<Cow<'a, str>, AccountedError> {
        unescape_with_memory(self.body, memory).map_err(|error| error.shifted(self.start))
    }
}

/// One token whose string bodies are kept as written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RawEvent<'a> {
    /// Begin a sequence of key and value pairs.
    BeginObject,
    /// End an object.
    EndObject,
    /// Property name, as written.
    Key(RawText<'a>),
    /// Begin a sequence of values.
    BeginArray,
    /// End an array.
    EndArray,
    /// Text value, as written.
    String(RawText<'a>),
    /// A complete JSON number, with its original spelling.
    Number(&'a str),
    /// A boolean literal.
    Bool(bool),
    /// The null literal.
    Null,
}

/// One raw event with the byte range of its token in the input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawLocated<'a> {
    /// The event, with its string bodies as written.
    pub event: RawEvent<'a>,
    /// Zero-based offset of the token's first byte.
    pub start: usize,
    /// Zero-based offset one past the token's last byte.
    pub end: usize,
}

/// Pull events from one document. Read through the final `Ok(None)` to
/// detect trailing data. Discard the reader after a failure.
#[derive(Debug)]
pub struct Reader<'a> {
    source: &'a str,
    at: usize,
    pub(super) grammar: Grammar,
    start: usize,
    pub(super) plain: bool,
    limits: Limits,
}

impl<'a> Reader<'a> {
    pub(super) fn exact(&mut self, options: Options<'_>) -> Result<&'a str, Error> {
        if !options.redact.is_empty() {
            return Err(self.error(Kind::Exact));
        }
        if self.source.len() > options.limits.output {
            return Err(self.error(Kind::Output));
        }
        self.drain()?;
        Ok(self.source)
    }

    /// Check the input size and UTF-8 before reading the first token.
    ///
    /// # Errors
    /// Return [`Kind::Input`] or [`Kind::Utf8`] at the first disallowed byte.
    #[inline]
    pub fn new(input: &'a [u8], limits: Limits) -> Result<Self, Error> {
        if input.len() > limits.input {
            return Err(Error {
                kind: Kind::Input,
                offset: limits.input,
            });
        }
        let source = core::str::from_utf8(input).map_err(|err| Error {
            kind: Kind::Utf8,
            offset: err.valid_up_to(),
        })?;
        Self::text(source, limits)
    }

    /// Read already validated UTF-8 without rescanning its encoding.
    ///
    /// # Errors
    /// Return an input error at the first byte over the size limit.
    #[inline]
    pub fn text(source: &'a str, limits: Limits) -> Result<Self, Error> {
        if source.len() > limits.input {
            return Err(Error {
                kind: Kind::Input,
                offset: limits.input,
            });
        }
        Ok(Self {
            source,
            at: 0,
            grammar: Grammar::default(),
            start: 0,
            plain: false,
            limits,
        })
    }

    /// Read the next event, borrowing unescaped text and number spellings.
    ///
    /// # Errors
    /// Return a syntax, nesting or working storage error.
    pub fn next_event(&mut self) -> Result<Option<Event<'a>>, Error> {
        self.step(Decode::Own)
    }

    /// Read the next event with the byte range of its token.
    ///
    /// The range covers the token alone: a separator before it is not part of
    /// it, and whitespace after it is not part of it. A number's lexeme is the
    /// text of its range, exactly as written.
    ///
    /// # Errors
    /// Return the same grammar and resource errors as [`Self::next_event`].
    pub fn next_located(&mut self) -> Result<Option<Located<'a>>, Error> {
        let Some(event) = self.step(Decode::Own)? else {
            return Ok(None);
        };
        Ok(Some(Located {
            event,
            start: self.start,
            end: self.at,
        }))
    }

    /// Read the next event with the byte range of its token, keeping each
    /// string body as written.
    ///
    /// A string body is checked for escape spelling and grammar, as
    /// [`Self::next_located`] checks it. A surrogate escape is not paired here,
    /// so a lone one is accepted as written and refused only by
    /// [`RawText::decode_with_memory`].
    ///
    /// The input and depth limits apply. Nothing is decoded, so
    /// [`Limits::work`] is unused: the account passed to
    /// [`RawText::decode_with_memory`] alone bounds the decoded text.
    ///
    /// # Errors
    ///
    /// Return [`Kind::Syntax`] for malformed input other than an unpaired
    /// surrogate escape, [`Kind::Depth`] beyond the depth limit, and
    /// [`Kind::Allocation`] when the nesting stack cannot grow.
    pub fn next_raw_located(&mut self) -> Result<Option<RawLocated<'a>>, Error> {
        let Some(event) = self.step(Decode::Raw)? else {
            return Ok(None);
        };
        let start = self.start;
        let event = match event {
            Event::BeginObject => RawEvent::BeginObject,
            Event::EndObject => RawEvent::EndObject,
            Event::Key(body) => RawEvent::Key(raw_text(&body, start)),
            Event::BeginArray => RawEvent::BeginArray,
            Event::EndArray => RawEvent::EndArray,
            Event::String(body) => RawEvent::String(raw_text(&body, start)),
            Event::Number(text) => RawEvent::Number(text),
            Event::Bool(value) => RawEvent::Bool(value),
            Event::Null => RawEvent::Null,
        };
        Ok(Some(RawLocated {
            event,
            start,
            end: self.at,
        }))
    }

    /// Read one event. Escaped keys and values borrow the supplied scratch
    /// until the next mutation. Its previous contents may be discarded.
    ///
    /// # Errors
    /// Return the same grammar and resource errors as [`Self::next_event`].
    #[inline]
    pub fn next_event_into<'s>(
        &mut self,
        scratch: &'s mut String,
    ) -> Result<Option<Event<'s>>, Error>
    where
        'a: 's,
    {
        self.step(Decode::Reuse(scratch))
    }

    /// Fill caller slots with consecutive events. Return the number written.
    /// A short batch validates the end of the document. A full batch needs
    /// another call or [`Self::finish`] to detect trailing data. Plain text
    /// borrows the input. Escaped text owns its slot's decode storage.
    ///
    /// # Errors
    /// Return [`Kind::Syntax`] for an empty destination, or the first
    /// grammar or resource error. Discard partial results on error.
    pub fn read_batch(&mut self, slots: &mut [Event<'a>]) -> Result<usize, Error> {
        if slots.is_empty() {
            return Err(self.syntax());
        }
        for (i, slot) in slots.iter_mut().enumerate() {
            let decode = match slot {
                Event::Key(Cow::Owned(s)) | Event::String(Cow::Owned(s)) => Decode::Slot(s),
                _ => Decode::Own,
            };
            let Some(event) = self.step(decode)? else {
                return Ok(i);
            };
            *slot = event;
        }
        Ok(slots.len())
    }

    /// Consume the next object and fill each requested name with its first
    /// matching raw value, or `None` if absent. Compare decoded names and
    /// validate every member. Values borrow the exact source spelling.
    /// The scratch string is available for escaped keys.
    ///
    /// # Errors
    /// Refuse a non-object, malformed content or exhausted limits. Discard
    /// partial results on error. Call [`Self::finish`] to check the suffix.
    pub fn select_fields(
        &mut self,
        fields: &mut [(&str, Option<&'a str>)],
        scratch: &mut String,
    ) -> Result<(), Error> {
        if self.step(Decode::Skip)? != Some(Event::BeginObject) {
            return Err(syntax(self.start));
        }
        for (_, value) in fields.iter_mut() {
            *value = None;
        }
        let mut missing = fields.len();
        while missing != 0 {
            match self.next_event_into(scratch)? {
                Some(Event::EndObject) => return Ok(()),
                Some(Event::Key(key)) => {
                    let raw = self.skip_value()?;
                    for (name, value) in fields.iter_mut() {
                        if value.is_none() && *name == key.as_ref() {
                            *value = Some(raw);
                            missing -= 1;
                        }
                    }
                }
                _ => return Err(syntax(self.start)),
            }
        }
        // Once every requested field is present, validate the rest without
        // decoding keys or comparing them against the selection.
        let depth = self.grammar.stack.len();
        while self.grammar.stack.len() >= depth {
            self.step(Decode::Skip)?;
        }
        Ok(())
    }

    /// Byte offset immediately after the last token or consumed whitespace.
    #[must_use]
    pub const fn position(&self) -> usize {
        self.at
    }

    /// Source range of the last successful event or skipped value, including
    /// quotes. Empty before reading and at end of input. Discard on error.
    #[must_use]
    pub const fn span(&self) -> Range<usize> {
        self.start..self.at
    }

    /// Consume the next value and return its original text without separators
    /// or surrounding whitespace. Nested content is validated. Call [`Self::finish`]
    /// to check the rest of the document.
    ///
    /// # Errors
    /// Refuse a key, closing delimiter, missing value, malformed input or
    /// exhausted limit.
    pub fn skip_value(&mut self) -> Result<&'a str, Error> {
        let depth = self.grammar.stack.len();
        if matches!(
            self.step(Decode::Skip)?,
            None | Some(Event::Key(_) | Event::EndArray | Event::EndObject)
        ) {
            return Err(Error {
                kind: Kind::Syntax,
                offset: self.start,
            });
        }
        let start = self.start;
        while self.grammar.stack.len() > depth {
            self.step(Decode::Skip)?;
        }
        self.start = start;
        self.part(start)
    }

    /// Validate the remaining input through the end of this document.
    ///
    /// # Errors
    /// Return the first grammar or resource error, including trailing data.
    pub fn finish(mut self) -> Result<(), Error> {
        self.drain()
    }

    fn drain(&mut self) -> Result<(), Error> {
        while self.step(Decode::Skip)?.is_some() {}
        Ok(())
    }

    #[expect(
        clippy::inline_always,
        reason = "specialize the shared grammar for validation, borrowed and owned decoding"
    )]
    #[inline(always)]
    fn step<'s>(&mut self, decode: Decode<'s, '_>) -> Result<Option<Event<'s>>, Error>
    where
        'a: 's,
    {
        self.space();
        self.start = self.at;
        self.plain = false;
        if let Some(separator @ (b',' | b':')) = self.peek() {
            self.grammar.separator(separator, self.at)?;
            self.at += 1;
            self.space();
            self.start = self.at;
        }
        let Some(byte) = self.peek() else {
            return if self.grammar.complete() {
                Ok(None)
            } else {
                Err(self.syntax())
            };
        };
        let key = self.grammar.begin(byte, self.at, self.limits.depth)?;
        let event = match byte {
            b'{' | b'[' | b'}' | b']' => {
                self.at += 1;
                structural(byte)
            }
            b'"' => {
                let (value, plain) = string(self.source, &mut self.at, decode, self.limits.work)?;
                self.plain = plain;
                if key {
                    Event::Key(value)
                } else {
                    Event::String(value)
                }
            }
            b'n' => self.literal(b"null", Event::Null)?,
            b't' => self.literal(b"true", Event::Bool(true))?,
            b'f' => self.literal(b"false", Event::Bool(false))?,
            b'-' | b'0'..=b'9' => {
                number(self.source.as_bytes(), &mut self.at).ok_or_else(|| self.syntax())?;
                Event::Number(self.part(self.start)?)
            }
            _ => return Err(self.syntax()),
        };
        Ok(Some(event))
    }

    fn literal(&mut self, word: &[u8], event: Event<'a>) -> Result<Event<'a>, Error> {
        for &byte in word {
            if !self.take(byte) {
                return Err(self.syntax());
            }
        }
        Ok(event)
    }

    fn part(&self, start: usize) -> Result<&'a str, Error> {
        self.source.get(start..self.at).ok_or_else(|| self.syntax())
    }

    fn space(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.at += 1;
        }
    }

    fn take(&mut self, byte: u8) -> bool {
        if self.peek() != Some(byte) {
            return false;
        }
        self.at += 1;
        true
    }

    fn peek(&self) -> Option<u8> {
        self.source.as_bytes().get(self.at).copied()
    }

    fn error(&self, kind: Kind) -> Error {
        Error {
            kind,
            offset: self.at,
        }
    }

    fn syntax(&self) -> Error {
        self.error(Kind::Syntax)
    }
}

#[inline]
pub(super) fn structural(byte: u8) -> Event<'static> {
    match byte {
        b'[' => Event::BeginArray,
        b']' => Event::EndArray,
        b'{' => Event::BeginObject,
        _ => Event::EndObject,
    }
}

fn syntax(offset: usize) -> Error {
    Error {
        kind: Kind::Syntax,
        offset,
    }
}

// The raw mode borrows every string body from the source. `quote` is the
// offset of the opening quotation mark, so the body begins one byte later.
fn raw_text<'a>(body: &Cow<'a, str>, quote: usize) -> RawText<'a> {
    let Cow::Borrowed(text) = body else {
        unreachable!("INVARIANT: the raw mode borrows every string body from the source")
    };
    RawText {
        body: text,
        start: quote + 1,
    }
}

// The caller has already identified an opening quote.
#[inline]
pub(super) fn string<'s>(
    source: &'s str,
    at: &mut usize,
    decode: Decode<'s, '_>,
    work: usize,
) -> Result<(Cow<'s, str>, bool), Error> {
    *at += 1;
    let body = *at;
    *at += plain_len(&source.as_bytes()[body..]);
    if source.as_bytes().get(*at).copied() == Some(b'"') {
        let part = source.get(body..*at).ok_or_else(|| syntax(*at))?;
        *at += 1;
        return Ok((Cow::Borrowed(part), true));
    }
    if matches!(decode, Decode::Raw) {
        return raw_string(source, at, body).map(|part| (part, false));
    }
    escaped_string(source, at, body, decode, work)
}

// Checks the spelling of every escape and borrows the body as written. A
// surrogate escape is not paired here: the decoder refuses an unpaired one.
fn raw_string<'s>(source: &'s str, at: &mut usize, body: usize) -> Result<Cow<'s, str>, Error> {
    loop {
        match source.as_bytes().get(*at).copied() {
            Some(b'"') => {
                let part = source.get(body..*at).ok_or_else(|| syntax(*at))?;
                *at += 1;
                return Ok(Cow::Borrowed(part));
            }
            Some(b'\\') => {
                *at += 1;
                escape_spelling(source.as_bytes(), at)?;
                *at += plain_len(&source.as_bytes()[*at..]);
            }
            _ => return Err(syntax(*at)),
        }
    }
}

// Start immediately after the backslash. Accepts the same spellings and
// reports the same offsets as `escape`, without decoding the character.
fn escape_spelling(bytes: &[u8], at: &mut usize) -> Result<(), Error> {
    let byte = *bytes.get(*at).ok_or_else(|| syntax(*at))?;
    *at += 1;
    match byte {
        b'"' | b'/' | b'\\' | b'n' | b'r' | b't' | b'b' | b'f' => Ok(()),
        b'u' => {
            quad(bytes, at)?;
            Ok(())
        }
        _ => Err(syntax(*at - 1)),
    }
}

fn escaped_string<'s>(
    source: &'s str,
    at: &mut usize,
    body: usize,
    mut decode: Decode<'s, '_>,
    work: usize,
) -> Result<(Cow<'s, str>, bool), Error> {
    let mut owned = String::new();
    let mut len = 0;
    let mut start = body;
    loop {
        let part = source.get(start..*at).ok_or_else(|| syntax(*at))?;
        let closed = source.as_bytes().get(*at) == Some(&b'"');
        *at += usize::from(closed);
        if !closed && source.as_bytes().get(*at).copied() != Some(b'\\') {
            return Err(syntax(*at));
        }
        if part.len() > work - len {
            return Err(Error {
                kind: Kind::Work,
                offset: *at,
            });
        }
        len += part.len();
        let escape = if closed {
            None
        } else {
            *at += 1;
            let ch = escape(source.as_bytes(), at)?;
            if ch.len_utf8() > work - len {
                return Err(Error {
                    kind: Kind::Work,
                    offset: *at,
                });
            }
            len += ch.len_utf8();
            Some(ch)
        };
        let target = match &mut decode {
            Decode::Own => Some(&mut owned),
            Decode::Slot(slot) => Some(&mut **slot),
            Decode::Reuse(scratch) => Some(&mut **scratch),
            // `string` sends a raw body to `raw_string`, so no raw body reaches here.
            Decode::Skip | Decode::Raw => None,
        };
        if let Some(out) = target {
            if start == body {
                out.clear();
            }
            if len > out.capacity() {
                out.try_reserve(len - out.len())
                    .map_err(|_allocation| Error {
                        kind: Kind::Allocation,
                        offset: *at,
                    })?;
            }
            out.push_str(part);
            if let Some(ch) = escape {
                out.push(ch);
            }
        }
        if closed {
            return Ok((
                match decode {
                    Decode::Own => Cow::Owned(owned),
                    Decode::Slot(slot) => Cow::Owned(core::mem::take(slot)),
                    Decode::Reuse(scratch) => Cow::Borrowed(scratch.as_str()),
                    Decode::Skip | Decode::Raw => Cow::Borrowed(part),
                },
                false,
            ));
        }
        start = *at;
        *at += plain_len(&source.as_bytes()[start..]);
    }
}

// Reads the four hexadecimal digits of a `\u` escape.
fn quad(bytes: &[u8], at: &mut usize) -> Result<u32, Error> {
    let mut code = 0;
    for _ in 0..4 {
        let digit = bytes
            .get(*at)
            .copied()
            .and_then(thin_rust_hex::nibble)
            .ok_or_else(|| syntax(*at))?;
        *at += 1;
        code = code * 16 + u32::from(digit);
    }
    Ok(code)
}

// Start immediately after the backslash. An error at bytes.len() means
// more input may complete this escape.
pub(super) fn escape(bytes: &[u8], at: &mut usize) -> Result<char, Error> {
    let byte = *bytes.get(*at).ok_or_else(|| syntax(*at))?;
    *at += 1;
    match byte {
        b'"' | b'/' | b'\\' => Ok(char::from(byte)),
        b'n' => Ok('\n'),
        b'r' => Ok('\r'),
        b't' => Ok('\t'),
        b'b' => Ok('\u{8}'),
        b'f' => Ok('\u{c}'),
        b'u' => {
            let mut code = quad(bytes, at)?;
            if (0xd800..=0xdbff).contains(&code) {
                for byte in b"\\u" {
                    if bytes.get(*at) != Some(byte) {
                        return Err(syntax(*at));
                    }
                    *at += 1;
                }
                let low = quad(bytes, at)?;
                if !(0xdc00..=0xdfff).contains(&low) {
                    return Err(syntax(*at));
                }
                code = 0x10000 + ((code - 0xd800) << 10) + low - 0xdc00;
            }
            char::from_u32(code).ok_or_else(|| syntax(*at))
        }
        _ => Err(syntax(*at - 1)),
    }
}

#[inline]
pub(super) fn number(bytes: &[u8], at: &mut usize) -> Option<()> {
    fn digits(bytes: &[u8], at: &mut usize) -> Option<()> {
        let start = *at;
        while bytes.get(*at).is_some_and(u8::is_ascii_digit) {
            *at += 1;
        }
        (*at != start).then_some(())
    }
    *at += usize::from(bytes.get(*at) == Some(&b'-'));
    if bytes.get(*at) == Some(&b'0') {
        *at += 1;
    } else {
        digits(bytes, at)?;
    }
    if bytes.get(*at) == Some(&b'.') {
        *at += 1;
        digits(bytes, at)?;
    }
    if matches!(bytes.get(*at), Some(b'e' | b'E')) {
        *at += 1;
        *at += usize::from(matches!(bytes.get(*at), Some(b'+' | b'-')));
        digits(bytes, at)?;
    }
    Some(())
}

// Keep short keys on the scalar path. Long strings need both delimiters
// and the first unescaped control, including a control before a delimiter.
#[inline]
pub(super) fn plain_len(input: &[u8]) -> usize {
    const SPECIAL: [bool; 256] = {
        let mut table = [false; 256];
        let mut i = 0;
        while i < 32 {
            table[i] = true;
            i += 1;
        }
        table[b'"' as usize] = true;
        table[b'\\' as usize] = true;
        table
    };
    if cfg!(target_arch = "wasm32") || input.len() < 64 {
        return thin_rust_byte_search::find_byte_in(input, &SPECIAL).unwrap_or(input.len());
    }
    if let Some(i) = thin_rust_byte_search::find_byte_in(&input[..8], &SPECIAL) {
        return i;
    }
    8 + long_run(&input[8..])
}

#[inline(never)]
fn long_run(rest: &[u8]) -> usize {
    thin_rust_byte_search::find_byte2_or_below(rest, b'"', b'\\', 32).unwrap_or(rest.len())
}
