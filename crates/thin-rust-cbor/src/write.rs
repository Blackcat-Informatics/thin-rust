// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use crate::head::{ARRAY, BREAK, BYTES, Head, MAP, NEGATIVE, SIMPLE, TAG, TEXT, UNSIGNED};
use crate::nesting::{Nesting, Shape};
use crate::{Error, Event, Float, Kind, Limits, refuse};
use alloc::vec::Vec;

/// Append one data item in the core deterministic encoding of RFC 8949,
/// section 4.2.1.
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
    /// Start a document at the end of `out`.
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
    /// 3 over another item is written as a tag. The output is not deterministic,
    /// and [`crate::Mode::Deterministic`] refuses it. The limits and the
    /// refusals of the reserved values still apply.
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
    /// Refuse an event that has no place in the document or no deterministic
    /// encoding: an indefinite length, [`Event::End`], tag 2 or 3 outside
    /// [`Event::Bignum`] and the reserved simple values 24 to 31. Refuse a map
    /// key that does not sort after the one before it, and an event that passes
    /// a limit. Every later call returns the same error.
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

    #[expect(
        clippy::too_many_lines,
        reason = "one arm for each kind of event, each a single encoding rule"
    )]
    fn append(&mut self, event: Event<'_>) -> Result<(), Error> {
        let start = self.position();
        if self.nesting.is_complete() {
            return refuse(Kind::Trailing, start);
        }
        if self.events >= self.limits.events {
            return refuse(Kind::Events, start);
        }
        self.events += 1;
        let mut content: &[u8] = &[];
        let mut shape = Shape::Scalar;
        let head = match event {
            Event::Unsigned(value) => Head::shortest(UNSIGNED, value),
            Event::Negative(value) => Head::shortest(NEGATIVE, value),
            Event::Bignum { negative, digits } if self.preserve => {
                self.put(start, &Head::shortest(TAG, 2 + u64::from(negative)), &[])?;
                content = digits;
                Head::shortest(BYTES, digits.len() as u64)
            }
            Event::Bignum { negative, digits } => {
                let zeros = digits.iter().take_while(|&&digit| digit == 0).count();
                let digits = &digits[zeros..];
                if digits.len() > 8 {
                    self.put(start, &Head::shortest(TAG, 2 + u64::from(negative)), &[])?;
                    content = digits;
                    Head::shortest(BYTES, digits.len() as u64)
                } else {
                    let value = digits
                        .iter()
                        .fold(0, |value, &digit| value << 8 | u64::from(digit));
                    Head::shortest(if negative { NEGATIVE } else { UNSIGNED }, value)
                }
            }
            Event::Bytes(bytes) => {
                content = bytes;
                Head::shortest(BYTES, bytes.len() as u64)
            }
            Event::Text(text) => {
                content = text.as_bytes();
                Head::shortest(TEXT, text.len() as u64)
            }
            Event::Float(float) => match if self.preserve {
                float
            } else {
                float.shortest()
            } {
                Float::Half(bits) => Head::fixed(0xf9, &bits.to_be_bytes()),
                Float::Single(bits) => Head::fixed(0xfa, &bits.to_be_bytes()),
                Float::Double(bits) => Head::fixed(0xfb, &bits.to_be_bytes()),
            },
            Event::Bool(value) => Head::shortest(SIMPLE, 20 + u64::from(value)),
            Event::Null => Head::shortest(SIMPLE, 22),
            Event::Undefined => Head::shortest(SIMPLE, 23),
            Event::Simple(24..=31) => return refuse(Kind::Reserved, start),
            // 20 to 23 are the encodings of false, true, null and undefined.
            Event::Simple(value) => Head::shortest(SIMPLE, u64::from(value)),
            Event::Tag(2 | 3) if !self.preserve => return refuse(Kind::Bignum, start),
            Event::Tag(number) => {
                shape = Shape::Tag;
                Head::shortest(TAG, number)
            }
            Event::BeginArray(Some(length)) => {
                shape = open(false, length);
                Head::shortest(ARRAY, length)
            }
            Event::BeginMap(Some(length)) => {
                shape = open(true, length);
                Head::shortest(MAP, length)
            }
            Event::BeginArray(None) if self.preserve => {
                shape = Shape::Open {
                    map: false,
                    length: None,
                };
                Head::fixed(ARRAY << 5 | 31, &[])
            }
            Event::BeginMap(None) if self.preserve => {
                shape = Shape::Open {
                    map: true,
                    length: None,
                };
                Head::fixed(MAP << 5 | 31, &[])
            }
            Event::End if self.preserve => {
                shape = Shape::End;
                Head::fixed(BREAK, &[])
            }
            Event::BeginArray(None) | Event::BeginMap(None) | Event::End => {
                return refuse(Kind::Indefinite, start);
            }
        };
        self.put(start, &head, content)?;
        self.nesting.accept(shape, &self.out[self.base..], start)
    }

    /// Append part of the item that starts at `start`.
    fn put(&mut self, start: usize, head: &Head, content: &[u8]) -> Result<(), Error> {
        if content.len() > self.limits.string {
            return refuse(Kind::String, start);
        }
        let head = head.as_bytes();
        let left = self.limits.output - self.position();
        if left < head.len() || left - head.len() < content.len() {
            return refuse(Kind::Output, start);
        }
        if self.out.try_reserve(head.len() + content.len()).is_err() {
            return refuse(Kind::Allocation, start);
        }
        self.out.extend_from_slice(head);
        self.out.extend_from_slice(content);
        Ok(())
    }
}

const fn open(map: bool, length: u64) -> Shape {
    Shape::Open {
        map,
        length: Some(length),
    }
}
