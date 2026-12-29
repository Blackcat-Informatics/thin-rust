// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use crate::head::{ARRAY, BREAK, BYTES, Head, MAP, NEGATIVE, SIMPLE, TAG, TEXT, UNSIGNED};
use crate::nesting::{Nesting, Shape};
use crate::{Error, Event, Float, Kind, Limits, refuse};
use alloc::vec::Vec;

/// Append one data item from its events.
///
/// [`Self::new`] writes the core deterministic encoding of RFC 8949, section
/// 4.2.1. [`Self::preserving`] keeps the events of a lax reader. The rest of
/// this text describes the deterministic writer.
///
/// The writer chooses the shortest form of each head and float. It writes a
/// bignum without leading zeros, and as an ordinary integer if it fits one. The
/// caller states each length and sends map keys in ascending order of their
/// encoded bytes. The writer checks both and sorts nothing.
///
/// A refusal removes the whole document and leaves the bytes that the output
/// held before it. Call [`Self::finish`]: a writer that is dropped before that
/// leaves an incomplete item in the output.
#[derive(Debug)]
pub struct Writer<'o> {
    out: &'o mut Vec<u8>,
    /// Keep the events as given, for [`Self::preserving`].
    preserve: bool,
    base: usize,
    limits: Limits,
    events: u64,
    nesting: Nesting,
    failed: Option<Error>,
}

impl<'o> Writer<'o> {
    /// Start a deterministic document at the end of `out`.
    pub const fn new(out: &'o mut Vec<u8>, limits: Limits) -> Self {
        Self {
            base: out.len(),
            out,
            preserve: false,
            limits,
            events: 0,
            nesting: Nesting::new(limits.depth, true),
            failed: None,
        }
    }

    /// Start a document that writes the events as they are given, for the
    /// events of a lax reader.
    ///
    /// The output reads back as the same events under [`crate::Mode::Lax`]. A
    /// bignum keeps its digits, a float its width, a container of indefinite
    /// length keeps its break, a map keeps the order of its keys and a tag 2 or
    /// 3 over another item is written as a tag. Each head takes its shortest
    /// form and each string a definite length, because the events do not record
    /// either.
    ///
    /// The output is deterministic only if the events already are, so
    /// [`crate::Mode::Deterministic`] can refuse it. The limits and the refusal
    /// of the reserved simple values still apply.
    pub const fn preserving(out: &'o mut Vec<u8>, limits: Limits) -> Self {
        Self {
            base: out.len(),
            out,
            preserve: true,
            limits,
            events: 0,
            nesting: Nesting::new(limits.depth, false),
            failed: None,
        }
    }

    /// Append one event.
    ///
    /// # Errors
    /// Refuse an event that has no place in the document, the reserved simple
    /// values 24 to 31 and an event that passes a limit. A deterministic writer
    /// also refuses an indefinite length, [`Event::End`], tag 2 or 3 outside
    /// [`Event::Bignum`] and a map key that does not sort after the one before
    /// it. Every later call returns the same error.
    pub fn event(&mut self, event: Event<'_>) -> Result<(), Error> {
        if let Some(error) = self.failed {
            return Err(error);
        }
        self.append(event).map_err(|error| self.fail(error))
    }

    /// End the document.
    ///
    /// # Errors
    /// Return the refusal of an earlier event, or [`Kind::Truncated`] if the
    /// item is not complete.
    pub fn finish(mut self) -> Result<(), Error> {
        if let Some(error) = self.failed {
            return Err(error);
        }
        if self.nesting.is_complete() {
            return Ok(());
        }
        let error = Error {
            kind: Kind::Truncated,
            offset: self.position(),
        };
        Err(self.fail(error))
    }

    fn position(&self) -> usize {
        self.out.len() - self.base
    }

    fn fail(&mut self, error: Error) -> Error {
        self.out.truncate(self.base);
        self.failed = Some(error);
        error
    }

    fn append(&mut self, event: Event<'_>) -> Result<(), Error> {
        let start = self.position();
        if self.nesting.is_complete() {
            return refuse(Kind::Trailing, start);
        }
        if self.events >= self.limits.events {
            return refuse(Kind::Events, start);
        }
        self.events += 1;
        match event {
            Event::Unsigned(value) => self.number(start, UNSIGNED, value),
            Event::Negative(value) => self.number(start, NEGATIVE, value),
            Event::Bignum { negative, digits } => self.bignum(start, negative, digits),
            Event::Bytes(bytes) => self.string(start, BYTES, bytes),
            Event::Text(text) => self.string(start, TEXT, text.as_bytes()),
            Event::Float(float) => self.float(start, float),
            Event::Bool(value) => self.number(start, SIMPLE, 20 + u64::from(value)),
            Event::Null => self.number(start, SIMPLE, 22),
            Event::Undefined => self.number(start, SIMPLE, 23),
            Event::Simple(24..=31) => refuse(Kind::Reserved, start),
            // 20 to 23 are the encodings of false, true, null and undefined.
            Event::Simple(value) => self.number(start, SIMPLE, u64::from(value)),
            Event::Tag(2 | 3) if !self.preserve => refuse(Kind::Bignum, start),
            Event::Tag(number) => self.token(start, Head::shortest(TAG, number), Shape::Tag),
            Event::BeginArray(length) => self.open(start, ARRAY, length),
            Event::BeginMap(length) => self.open(start, MAP, length),
            Event::End if self.preserve => self.token(start, Head::bits(BREAK, 0, 0), Shape::End),
            Event::End => refuse(Kind::Indefinite, start),
        }
    }

    /// Append an item that is the shortest head of `argument` alone.
    fn number(&mut self, start: usize, major: u8, argument: u64) -> Result<(), Error> {
        self.head(start, Head::shortest(major, argument), 0)?;
        self.nesting.scalar(&self.out[self.base..], start)
    }

    fn float(&mut self, start: usize, float: Float) -> Result<(), Error> {
        let float = if self.preserve {
            float
        } else {
            float.shortest()
        };
        let head = match float {
            Float::Half(bits) => Head::bits(0xf9, u64::from(bits), 2),
            Float::Single(bits) => Head::bits(0xfa, u64::from(bits), 4),
            Float::Double(bits) => Head::bits(0xfb, bits, 8),
        };
        self.token(start, head, Shape::Scalar)
    }

    fn string(&mut self, start: usize, major: u8, content: &[u8]) -> Result<(), Error> {
        if content.len() > self.limits.string {
            return refuse(Kind::String, start);
        }
        let head = Head::shortest(major, content.len() as u64);
        self.head(start, head, content.len())?;
        self.out.extend_from_slice(content);
        self.nesting.scalar(&self.out[self.base..], start)
    }

    fn bignum(&mut self, start: usize, negative: bool, digits: &[u8]) -> Result<(), Error> {
        let digits = if self.preserve {
            digits
        } else {
            let zeros = digits.iter().take_while(|&&digit| digit == 0).count();
            let digits = &digits[zeros..];
            if digits.len() <= 8 {
                let value = digits
                    .iter()
                    .fold(0, |value, &digit| value << 8 | u64::from(digit));
                let major = if negative { NEGATIVE } else { UNSIGNED };
                return self.number(start, major, value);
            }
            digits
        };
        self.head(start, Head::shortest(TAG, 2 + u64::from(negative)), 0)?;
        self.string(start, BYTES, digits)
    }

    fn open(&mut self, start: usize, major: u8, length: Option<u64>) -> Result<(), Error> {
        let head = match length {
            Some(length) => Head::shortest(major, length),
            None if self.preserve => Head::bits(major << 5 | 31, 0, 0),
            None => return refuse(Kind::Indefinite, start),
        };
        let map = major == MAP;
        self.token(start, head, Shape::Open { map, length })
    }

    /// Append a head that opens, tags or ends an item.
    fn token(&mut self, start: usize, head: Head, shape: Shape) -> Result<(), Error> {
        self.head(start, head, 0)?;
        self.nesting.accept(shape, &self.out[self.base..], start)
    }

    /// Append a head of the item that starts at `start`, with room for
    /// `content` bytes after it.
    #[inline]
    fn head(&mut self, start: usize, head: Head, content: usize) -> Result<(), Error> {
        let len = head.len();
        let left = self.limits.output - self.position();
        if left < len || left - len < content {
            return refuse(Kind::Output, start);
        }
        if self.out.try_reserve(len + content).is_err() {
            return refuse(Kind::Allocation, start);
        }
        head.push(self.out);
        Ok(())
    }
}
