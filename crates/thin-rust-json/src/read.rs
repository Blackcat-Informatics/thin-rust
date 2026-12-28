// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use super::stack::Stack;
use super::{Error, Event, Kind, Limits, Options};
use alloc::{borrow::Cow, string::String};
use core::ops::Range;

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

enum Decode<'s> {
    Own,
    Reuse(&'s mut String),
    Skip,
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

/// Pull events from one document. Read through the final `Ok(None)` to
/// detect trailing data. Discard the reader after a failure.
#[derive(Debug)]
pub struct Reader<'a> {
    source: &'a str,
    at: usize,
    pub(super) started: bool,
    pub(super) stack: Stack<State, 16>,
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
            started: false,
            stack: Stack::default(),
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
        let depth = self.stack.len();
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
        while self.stack.len() > depth {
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

    #[inline]
    fn step<'s>(&mut self, decode: Decode<'s>) -> Result<Option<Event<'s>>, Error>
    where
        'a: 's,
    {
        self.space();
        self.start = self.at;
        self.plain = false;
        match self.stack.last_mut().copied() {
            None if self.started => {
                return if self.at == self.source.len() {
                    Ok(None)
                } else {
                    Err(self.syntax())
                };
            }
            None => self.started = true,
            Some(state @ (State::Object | State::AfterObject | State::Key)) => {
                if !matches!(state, State::Key) && self.take(b'}') {
                    self.stack.pop();
                    return Ok(Some(Event::EndObject));
                }
                if matches!(state, State::AfterObject) {
                    self.require(b',')?;
                }
                self.start = self.at;
                let key = self.string(decode)?;
                self.replace(State::Colon);
                return Ok(Some(Event::Key(key)));
            }
            Some(state @ (State::Colon | State::ObjectValue)) => {
                if matches!(state, State::Colon) {
                    self.require(b':')?;
                }
                self.replace(State::AfterObject);
            }
            Some(state @ (State::Array | State::AfterArray | State::ArrayValue)) => {
                if !matches!(state, State::ArrayValue) && self.take(b']') {
                    self.stack.pop();
                    return Ok(Some(Event::EndArray));
                }
                if matches!(state, State::AfterArray) {
                    self.require(b',')?;
                }
                self.replace(State::AfterArray);
            }
        }
        self.start = self.at;
        self.value(decode).map(Some)
    }

    fn replace(&mut self, state: State) {
        if let Some(top) = self.stack.last_mut() {
            *top = state;
        }
    }

    #[inline]
    fn value<'s>(&mut self, decode: Decode<'s>) -> Result<Event<'s>, Error>
    where
        'a: 's,
    {
        match self.peek() {
            Some(b'{' | b'[') => {
                if self.stack.len() == self.limits.depth {
                    return Err(self.error(Kind::Depth));
                }
                if self.take(b'{') {
                    self.stack
                        .push(State::Object)
                        .map_err(|_allocation| self.error(Kind::Allocation))?;
                    Ok(Event::BeginObject)
                } else {
                    self.at += 1;
                    self.stack
                        .push(State::Array)
                        .map_err(|_allocation| self.error(Kind::Allocation))?;
                    Ok(Event::BeginArray)
                }
            }
            Some(b'"') => self.string(decode).map(Event::String),
            Some(b'n') => self.literal(b"null", Event::Null),
            Some(b't') => self.literal(b"true", Event::Bool(true)),
            Some(b'f') => self.literal(b"false", Event::Bool(false)),
            Some(b'-' | b'0'..=b'9') => {
                let start = self.at;
                number(self.source.as_bytes(), &mut self.at).ok_or_else(|| self.syntax())?;
                self.part(start).map(Event::Number)
            }
            _ => Err(self.syntax()),
        }
    }

    fn literal(&mut self, word: &[u8], event: Event<'a>) -> Result<Event<'a>, Error> {
        for &byte in word {
            if !self.take(byte) {
                return Err(self.syntax());
            }
        }
        Ok(event)
    }

    fn string<'s>(&mut self, mut decode: Decode<'s>) -> Result<Cow<'s, str>, Error>
    where
        'a: 's,
    {
        if !self.take(b'"') {
            return Err(self.syntax());
        }
        let body = self.at;
        self.at += plain_len(&self.source.as_bytes()[body..]);
        if self.peek() == Some(b'"') {
            let part = self.part(body)?;
            self.at += 1;
            self.plain = true;
            return Ok(Cow::Borrowed(part));
        }
        let mut owned = String::new();
        let mut len = 0;
        let mut start = body;
        loop {
            let part = self.part(start)?;
            let closed = self.take(b'"');
            if !closed && self.peek() != Some(b'\\') {
                return Err(self.syntax());
            }
            if part.len() > self.limits.work - len {
                return Err(self.error(Kind::Work));
            }
            len += part.len();
            let escape = if closed {
                None
            } else {
                self.at += 1;
                let ch = self.escape()?;
                if ch.len_utf8() > self.limits.work - len {
                    return Err(self.error(Kind::Work));
                }
                len += ch.len_utf8();
                Some(ch)
            };
            let target = match &mut decode {
                Decode::Own => Some(&mut owned),
                Decode::Reuse(scratch) => Some(&mut **scratch),
                Decode::Skip => None,
            };
            if let Some(out) = target {
                if start == body {
                    out.clear();
                }
                if len > out.capacity() {
                    out.try_reserve(len - out.len())
                        .map_err(|_allocation| self.error(Kind::Allocation))?;
                }
                out.push_str(part);
                if let Some(ch) = escape {
                    out.push(ch);
                }
            }
            if closed {
                return Ok(match decode {
                    Decode::Own => Cow::Owned(owned),
                    Decode::Reuse(scratch) => Cow::Borrowed(scratch.as_str()),
                    Decode::Skip => Cow::Borrowed(part),
                });
            }
            start = self.at;
            self.at += plain_len(&self.source.as_bytes()[start..]);
        }
    }

    fn escape(&mut self) -> Result<char, Error> {
        let byte = self.peek().ok_or_else(|| self.syntax())?;
        self.at += 1;
        match byte {
            b'"' | b'/' | b'\\' => Ok(char::from(byte)),
            b'n' => Ok('\n'),
            b'r' => Ok('\r'),
            b't' => Ok('\t'),
            b'b' => Ok('\u{8}'),
            b'f' => Ok('\u{c}'),
            b'u' => {
                let mut code = self.quad()?;
                if (0xd800..=0xdbff).contains(&code) {
                    if !(self.take(b'\\') && self.take(b'u')) {
                        return Err(self.syntax());
                    }
                    let low = self.quad()?;
                    if !(0xdc00..=0xdfff).contains(&low) {
                        return Err(self.syntax());
                    }
                    code = 0x10000 + ((code - 0xd800) << 10) + low - 0xdc00;
                }
                char::from_u32(code).ok_or_else(|| self.syntax())
            }
            _ => Err(Error {
                kind: Kind::Syntax,
                offset: self.at - 1,
            }),
        }
    }

    fn quad(&mut self) -> Result<u32, Error> {
        let mut code = 0;
        for _ in 0..4 {
            let digit = self
                .peek()
                .and_then(|b| char::from(b).to_digit(16))
                .ok_or_else(|| self.syntax())?;
            self.at += 1;
            code = code * 16 + digit;
        }
        Ok(code)
    }

    fn part(&self, start: usize) -> Result<&'a str, Error> {
        self.source.get(start..self.at).ok_or_else(|| self.syntax())
    }

    fn space(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.at += 1;
        }
    }

    fn require(&mut self, byte: u8) -> Result<(), Error> {
        if !self.take(byte) {
            return Err(self.syntax());
        }
        self.space();
        Ok(())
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
    // Limit lookahead before checking controls. A decoded string may
    // contain many line breaks without a single quote or backslash.
    let mut offset = 8;
    for rest in input[8..].chunks(512) {
        let end = thin_rust_byte_search::find_byte2(rest, b'"', b'\\').unwrap_or(rest.len());
        let (blocks, tail) = rest[..end].as_chunks::<32>();
        for block in blocks {
            if block.iter().copied().min().is_some_and(|b| b < 32)
                && let Some(at) = thin_rust_byte_search::find_byte_in(block, &SPECIAL)
            {
                return offset + at;
            }
            offset += 32;
        }
        if let Some(at) = thin_rust_byte_search::find_byte_in(tail, &SPECIAL) {
            return offset + at;
        }
        offset += tail.len();
        if end < rest.len() {
            break;
        }
    }
    offset
}
