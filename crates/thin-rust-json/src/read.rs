// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use super::{Error, Event, Kind, Limits, Options};
use alloc::{borrow::Cow, string::String, vec::Vec};

#[derive(Debug, Clone, Copy)]
enum State {
    Array,
    Object,
    Colon,
    AfterArray,
    AfterObject,
}

/// Pull events from one document. Read through the final `Ok(None)` to
/// detect trailing data. Discard the reader after a failure.
#[derive(Debug)]
pub struct Reader<'a> {
    source: &'a str,
    at: usize,
    started: bool,
    stack: Vec<State>,
    limits: Limits,
}

impl<'a> Reader<'a> {
    pub(super) fn exact(mut self, options: Options<'_>) -> Result<&'a str, Error> {
        if !options.redact.is_empty() {
            return Err(self.error(Kind::Exact));
        }
        if self.source.len() > options.limits.output {
            return Err(self.error(Kind::Output));
        }
        while self.next_event()?.is_some() {}
        Ok(self.source)
    }

    /// Check the input size and UTF-8 before reading the first token.
    ///
    /// # Errors
    /// Return [`Kind::Input`] or [`Kind::Utf8`] at the first disallowed byte.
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

    pub(super) fn text(source: &'a str, limits: Limits) -> Result<Self, Error> {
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
            stack: Vec::new(),
            limits,
        })
    }

    /// Read the next event, borrowing unescaped text and number spellings.
    ///
    /// # Errors
    /// Return a syntax, nesting or working storage error.
    pub fn next_event(&mut self) -> Result<Option<Event<'a>>, Error> {
        self.space();
        match self.stack.last().copied() {
            None if self.started => {
                return if self.at == self.source.len() {
                    Ok(None)
                } else {
                    Err(self.syntax())
                };
            }
            None => self.started = true,
            Some(state @ (State::Object | State::AfterObject)) => {
                if self.take(b'}') {
                    self.stack.pop();
                    return Ok(Some(Event::EndObject));
                }
                if matches!(state, State::AfterObject) {
                    self.require(b',')?;
                }
                let key = self.string()?;
                self.replace(State::Colon);
                return Ok(Some(Event::Key(key)));
            }
            Some(State::Colon) => {
                self.require(b':')?;
                self.replace(State::AfterObject);
            }
            Some(state @ (State::Array | State::AfterArray)) => {
                if self.take(b']') {
                    self.stack.pop();
                    return Ok(Some(Event::EndArray));
                }
                if matches!(state, State::AfterArray) {
                    self.require(b',')?;
                }
                self.replace(State::AfterArray);
            }
        }
        self.value().map(Some)
    }

    fn replace(&mut self, state: State) {
        if let Some(top) = self.stack.last_mut() {
            *top = state;
        }
    }

    fn value(&mut self) -> Result<Event<'a>, Error> {
        match self.peek() {
            Some(b'{' | b'[') => {
                if self.stack.len() == self.limits.depth {
                    return Err(self.error(Kind::Depth));
                }
                if self.take(b'{') {
                    self.stack.push(State::Object);
                    Ok(Event::BeginObject)
                } else {
                    self.at += 1;
                    self.stack.push(State::Array);
                    Ok(Event::BeginArray)
                }
            }
            Some(b'"') => self.string().map(Event::String),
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

    fn string(&mut self) -> Result<Cow<'a, str>, Error> {
        if !self.take(b'"') {
            return Err(self.syntax());
        }
        let mut text = String::new();
        let mut start = self.at;
        loop {
            match self.peek() {
                Some(b'"' | b'\\') => {
                    let part = self.part(start)?;
                    let closed = self.take(b'"');
                    if closed && text.is_empty() {
                        return Ok(Cow::Borrowed(part));
                    }
                    if part.len() > self.limits.work - text.len() {
                        return Err(self.error(Kind::Work));
                    }
                    text.push_str(part);
                    if closed {
                        return Ok(Cow::Owned(text));
                    }
                    self.at += 1;
                    let ch = self.escape()?;
                    if ch.len_utf8() > self.limits.work - text.len() {
                        return Err(self.error(Kind::Work));
                    }
                    text.push(ch);
                    start = self.at;
                }
                None | Some(0..=31) => return Err(self.syntax()),
                Some(_) => self.at += 1,
            }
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
