// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use crate::head::{ARRAY, BREAK, BYTES, MAP, NEGATIVE, SIMPLE, TAG, TEXT, UNSIGNED, shortest_len};
use crate::nesting::{Nesting, Shape};
use crate::{Error, Event, Float, Kind, Limits, Mode, Policy, refuse};
use alloc::{string::String, vec::Vec};

/// One event with the byte range of its token in the input.
///
/// A token is one head with its content: a whole string with its chunks, a
/// bignum with its tag, or the head alone of a tag, an array or a map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Located<'a> {
    /// The event.
    pub event: Event<'a>,
    /// Zero-based offset of the token's first byte.
    pub start: usize,
    /// Zero-based offset one past the token's last byte. The next token starts
    /// here, so that the ranges of all events give the whole input.
    pub end: usize,
}

/// Read the events of one data item that fills its input.
///
/// Read until `Ok(None)`: only then is the item complete and nothing follows
/// it. The reader keeps the open containers on the heap, so that depth never
/// uses the call stack. It borrows a definite-length string from the input and
/// joins the chunks of an indefinite-length one in a buffer that it reuses.
#[derive(Debug)]
pub struct Reader<'a> {
    input: &'a [u8],
    policy: Policy<'a>,
    limits: Limits,
    position: usize,
    events: u64,
    nesting: Nesting,
    bytes: Vec<u8>,
    text: String,
    failed: Option<Error>,
}

/// An event, or the kind of string that waits in a buffer of the reader.
enum Token<'a> {
    Whole(Event<'a>),
    Bytes,
    Text,
    Bignum { negative: bool },
}

impl<'a> Reader<'a> {
    /// Start at the first byte of `input`.
    ///
    /// # Errors
    /// [`Kind::Input`] if the input is longer than [`Limits::input`].
    pub const fn new(input: &'a [u8], policy: Policy<'a>, limits: Limits) -> Result<Self, Error> {
        if input.len() > limits.input {
            return refuse(Kind::Input, limits.input);
        }
        Ok(Self {
            input,
            policy,
            limits,
            position: 0,
            events: 0,
            nesting: Nesting::new(limits.depth, matches!(policy.mode, Mode::Deterministic)),
            bytes: Vec::new(),
            text: String::new(),
            failed: None,
        })
    }

    /// Read the next event, or `None` after the complete item. The event
    /// borrows from the reader until the next call.
    ///
    /// # Errors
    /// Refuse input that is not well-formed, that the policy does not accept
    /// or that passes a limit. Every later call returns the same error.
    pub fn next_event(&mut self) -> Result<Option<Located<'_>>, Error> {
        if let Some(error) = self.failed {
            return Err(error);
        }
        let start = self.position;
        let token = match self.token(start) {
            Ok(Some(token)) => token,
            Ok(None) => return Ok(None),
            Err(error) => {
                self.failed = Some(error);
                return Err(error);
            }
        };
        let event = match token {
            Token::Whole(event) => event,
            Token::Bytes => Event::Bytes(&self.bytes),
            Token::Text => Event::Text(&self.text),
            Token::Bignum { negative } => Event::Bignum {
                negative,
                digits: &self.bytes,
            },
        };
        Ok(Some(Located {
            event,
            start,
            end: self.position,
        }))
    }

    /// Check the rest of the input.
    ///
    /// # Errors
    /// The first refusal of [`Self::next_event`].
    pub fn finish(mut self) -> Result<(), Error> {
        while self.next_event()?.is_some() {}
        Ok(())
    }

    const fn deterministic(&self) -> bool {
        matches!(self.policy.mode, Mode::Deterministic)
    }

    fn token(&mut self, start: usize) -> Result<Option<Token<'a>>, Error> {
        let Some(&first) = self.input.get(start) else {
            if self.nesting.is_complete() {
                return Ok(None);
            }
            return refuse(Kind::Truncated, start);
        };
        if self.nesting.is_complete() {
            return refuse(Kind::Trailing, start);
        }
        if self.events >= self.limits.events {
            return refuse(Kind::Events, start);
        }
        self.events += 1;
        let (token, shape) = if first == BREAK {
            self.position += 1;
            (Token::Whole(Event::End), Shape::End)
        } else {
            self.item(start)?
        };
        self.nesting
            .accept(shape, &self.input[..self.position], start)?;
        Ok(Some(token))
    }

    fn item(&mut self, start: usize) -> Result<(Token<'a>, Shape), Error> {
        let (first, argument) = self.head()?;
        let (event, shape) = match (first >> 5, argument) {
            (BYTES, length) => {
                let token = match self.byte_string(start, length)? {
                    Some(bytes) => Token::Whole(Event::Bytes(bytes)),
                    None => Token::Bytes,
                };
                return Ok((token, Shape::Scalar));
            }
            (TEXT, length) => return Ok((self.text_string(start, length)?, Shape::Scalar)),
            (ARRAY, length) => (
                Event::BeginArray(length),
                Shape::Open { map: false, length },
            ),
            (MAP, length) => (Event::BeginMap(length), Shape::Open { map: true, length }),
            (UNSIGNED, Some(value)) => (Event::Unsigned(value), Shape::Scalar),
            (NEGATIVE, Some(value)) => (Event::Negative(value), Shape::Scalar),
            (TAG, Some(number @ (2 | 3))) if self.bignum_follows() => {
                return Ok((self.bignum(start, number == 3)?, Shape::Scalar));
            }
            (TAG, Some(number)) => {
                // Tag 2 or 3 over another item is well-formed but not a bignum. A
                // deterministic reader refuses it, and a lax one reads it as a tag.
                if self.deterministic() && matches!(number, 2 | 3) {
                    return refuse(Kind::Bignum, start);
                }
                if !self.policy.tags.contains(&number) {
                    return refuse(Kind::Tag, start);
                }
                (Event::Tag(number), Shape::Tag)
            }
            (_, Some(argument)) => (self.simple(start, first, argument)?, Shape::Scalar),
            // `head` gives an indefinite length to a string, an array or a map alone.
            (_, None) => return refuse(Kind::Reserved, start),
        };
        Ok((Token::Whole(event), shape))
    }

    /// Read a head. The argument is absent for an indefinite length.
    fn head(&mut self) -> Result<(u8, Option<u64>), Error> {
        let start = self.position;
        let first = self.take(1)?[0];
        let argument = match first & 31 {
            info @ 0..=23 => u64::from(info),
            info @ 24..=27 => self
                .take(1 << (info - 24))?
                .iter()
                .fold(0, |value, &byte| value << 8 | u64::from(byte)),
            31 if (BYTES..=MAP).contains(&(first >> 5)) => {
                if self.deterministic() {
                    return refuse(Kind::Indefinite, start);
                }
                return Ok((first, None));
            }
            31 if first == BREAK => return refuse(Kind::Break, start),
            _ => return refuse(Kind::Reserved, start),
        };
        if self.deterministic()
            && first >> 5 != SIMPLE
            && self.position - start != shortest_len(argument)
        {
            return refuse(Kind::Head, start);
        }
        Ok((first, Some(argument)))
    }

    fn take(&mut self, length: u64) -> Result<&'a [u8], Error> {
        let rest = &self.input[self.position..];
        match usize::try_from(length).ok().and_then(|len| rest.get(..len)) {
            Some(bytes) => {
                self.position += bytes.len();
                Ok(bytes)
            }
            None => refuse(Kind::Truncated, self.input.len()),
        }
    }

    /// Read the content of a string from `start` that holds `held` bytes so far.
    fn content(&mut self, start: usize, length: u64, held: usize) -> Result<&'a [u8], Error> {
        if length > (self.limits.string - held) as u64 {
            return refuse(Kind::String, start);
        }
        self.take(length)
    }

    /// Read the next chunk of the string from `start`, or its break.
    fn chunk(&mut self, start: usize, major: u8, held: usize) -> Result<Option<&'a [u8]>, Error> {
        let at = self.position;
        match self.input.get(at) {
            Some(&BREAK) => {
                self.position += 1;
                return Ok(None);
            }
            Some(first) if first >> 5 != major => return refuse(Kind::Chunk, at),
            _ => {}
        }
        match self.head()? {
            (_, Some(length)) => self.content(start, length, held).map(Some),
            (_, None) => refuse(Kind::Chunk, at),
        }
    }

    /// Borrow a byte string, or join its chunks in `self.bytes`.
    fn byte_string(
        &mut self,
        start: usize,
        length: Option<u64>,
    ) -> Result<Option<&'a [u8]>, Error> {
        if let Some(length) = length {
            return self.content(start, length, 0).map(Some);
        }
        self.bytes.clear();
        while let Some(chunk) = self.chunk(start, BYTES, self.bytes.len())? {
            if self.bytes.try_reserve(chunk.len()).is_err() {
                return refuse(Kind::Allocation, start);
            }
            self.bytes.extend_from_slice(chunk);
        }
        Ok(None)
    }

    fn text_string(&mut self, start: usize, length: Option<u64>) -> Result<Token<'a>, Error> {
        if let Some(length) = length {
            let bytes = self.content(start, length, 0)?;
            return Ok(Token::Whole(Event::Text(self.utf8(bytes)?)));
        }
        self.text.clear();
        while let Some(chunk) = self.chunk(start, TEXT, self.text.len())? {
            let chunk = self.utf8(chunk)?;
            if self.text.try_reserve(chunk.len()).is_err() {
                return refuse(Kind::Allocation, start);
            }
            self.text.push_str(chunk);
        }
        Ok(Token::Text)
    }

    /// Check the content that ends at the current position.
    fn utf8(&self, bytes: &'a [u8]) -> Result<&'a str, Error> {
        core::str::from_utf8(bytes).map_err(|error| Error {
            kind: Kind::Utf8,
            offset: self.position - bytes.len() + error.valid_up_to(),
        })
    }

    /// Whether the item after a tag 2 or 3 starts with a byte string. The end of
    /// the input counts, so that the truncation is reported by the bignum.
    fn bignum_follows(&self) -> bool {
        self.input
            .get(self.position)
            .is_none_or(|&first| first >> 5 == BYTES)
    }

    /// Read the digits after tag 2 or 3, which encloses a byte string.
    fn bignum(&mut self, start: usize, negative: bool) -> Result<Token<'a>, Error> {
        let (_, length) = self.head()?;
        let Some(digits) = self.byte_string(start, length)? else {
            return Ok(Token::Bignum { negative });
        };
        if self.deterministic() && (digits.len() <= 8 || digits[0] == 0) {
            return refuse(Kind::Integer, start);
        }
        Ok(Token::Whole(Event::Bignum { negative, digits }))
    }

    /// Interpret a head of major type 7.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the first byte states the width that the argument was read with"
    )]
    fn simple(&self, start: usize, first: u8, argument: u64) -> Result<Event<'a>, Error> {
        let float = match first & 31 {
            20 => return Ok(Event::Bool(false)),
            21 => return Ok(Event::Bool(true)),
            22 => return Ok(Event::Null),
            23 => return Ok(Event::Undefined),
            24 if argument < 32 => return refuse(Kind::Reserved, start),
            25 => Float::Half(argument as u16),
            26 => Float::Single(argument as u32),
            27 => Float::Double(argument),
            _ => return Ok(Event::Simple(argument as u8)),
        };
        if self.deterministic() && float != float.shortest() {
            return refuse(Kind::Float, start);
        }
        Ok(Event::Float(float))
    }
}
