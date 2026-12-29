// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use super::{Error, Event, Kind, Limits, StreamReader, read, utf8};

/// One event or part of a decoded string. An empty key or value has a
/// start and end with no intervening text. Part boundaries have no meaning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fragment<'a> {
    /// A container boundary, number, boolean or null.
    Event(Event<'a>),
    /// Open a property name.
    BeginKey,
    /// Open a string value.
    BeginString,
    /// Nonempty decoded UTF-8 text inside a key or value.
    Text(&'a str),
    /// Close the current key or value.
    EndString,
}

/// Stream JSON strings and keys as decoded fragments. Storage for a split
/// character is fixed, independent of the string length. Earlier fragments
/// can be delivered before a later error. Discard the reader on failure.
#[derive(Debug)]
pub struct FragmentReader {
    reader: StreamReader,
    max_string: usize,
    remaining: Option<usize>,
    // One UTF-8 scalar or two adjacent UTF-16 escapes.
    carry: [u8; 12],
    used: usize,
}

impl FragmentReader {
    /// Bound each encoded key or string including quotes by `max_string`
    /// and every other token by `max_token`. Input and depth limits apply.
    /// No whole string is decoded into scratch, so `Limits::work` is unused.
    #[must_use]
    pub fn new(limits: Limits, max_token: usize, max_string: usize) -> Self {
        Self {
            reader: StreamReader::new(limits, max_token),
            max_string,
            remaining: None,
            carry: [0; 12],
            used: 0,
        }
    }

    /// Total bytes consumed, including any unfinished scalar.
    #[must_use]
    pub const fn position(&self) -> usize {
        self.reader.position()
    }

    /// Heap bytes reserved for nesting and split non-string tokens.
    #[must_use]
    pub fn retained_bytes(&self) -> usize {
        self.reader.retained_bytes()
    }

    /// Consume through the next event or fragment. On `None`, supply more
    /// bytes or call [`Self::finish`] at EOF. Text ends at scalar boundaries.
    ///
    /// # Errors
    /// Refuse invalid grammar, UTF-8, escapes and exhausted resource limits.
    pub fn next_fragment<'s, 'a: 's>(
        &'s mut self,
        chunk: &mut &'a [u8],
    ) -> Result<Option<Fragment<'s>>, Error> {
        if let Some(room) = self.remaining {
            self.reader.check_input(chunk.len())?;
            return self.piece(chunk, room);
        }
        self.reader.prefix(chunk)?;
        if self.reader.pending.is_empty() && chunk.first() == Some(&b'"') {
            let offset = self.position();
            let room = self.max_string.checked_sub(1).ok_or(Error {
                kind: Kind::Token,
                offset,
            })?;
            let key = self
                .reader
                .grammar
                .begin(b'"', offset, self.reader.limits.depth)?;
            self.reader.offset += 1;
            *chunk = &chunk[1..];
            self.remaining = Some(room);
            return Ok(Some(if key {
                Fragment::BeginKey
            } else {
                Fragment::BeginString
            }));
        }
        self.reader
            .token(chunk)
            .map(|event| event.map(Fragment::Event))
    }

    /// Check the document at EOF and yield any final number. Call once.
    ///
    /// # Errors
    /// Refuse invalid or incomplete input and exhausted resource limits.
    pub fn finish(&mut self) -> Result<Option<Fragment<'_>>, Error> {
        if self.remaining.is_some() {
            let partial_utf8 = self.used != 0 && self.carry[0] != b'\\';
            return Err(Error {
                kind: if partial_utf8 {
                    Kind::Utf8
                } else {
                    Kind::Syntax
                },
                offset: if partial_utf8 {
                    self.position() - self.used
                } else {
                    self.position()
                },
            });
        }
        self.reader.finish().map(|event| event.map(Fragment::Event))
    }

    fn piece<'s, 'a: 's>(
        &'s mut self,
        chunk: &mut &'a [u8],
        room: usize,
    ) -> Result<Option<Fragment<'s>>, Error> {
        if chunk.is_empty() {
            return Ok(None);
        }
        let start = self.position();
        if room == 0 {
            return Err(Error {
                kind: Kind::Token,
                offset: start,
            });
        }
        let bytes = &chunk[..room.min(chunk.len())];
        let (used, result) = if self.used != 0 || bytes[0] == b'\\' {
            Self::scalar(&mut self.carry, &mut self.used, bytes, start)?
        } else if bytes[0] == b'"' {
            (1, Some(Fragment::EndString))
        } else {
            let len = read::plain_len(bytes);
            if len == 0 {
                return Err(Error {
                    kind: Kind::Syntax,
                    offset: start,
                });
            }
            match core::str::from_utf8(&bytes[..len]) {
                Ok(text) => (len, Some(Fragment::Text(text))),
                Err(e) if e.error_len().is_some() || len < bytes.len() => {
                    return Err(Error {
                        kind: Kind::Utf8,
                        offset: start + e.valid_up_to(),
                    });
                }
                Err(e) => {
                    let end = e.valid_up_to();
                    let tail = &bytes[end..];
                    self.carry[..tail.len()].copy_from_slice(tail);
                    self.used = tail.len();
                    let text = utf8(&bytes[..end], start)?;
                    (len, (!text.is_empty()).then_some(Fragment::Text(text)))
                }
            }
        };
        self.reader.offset += used;
        self.remaining = if matches!(result, Some(Fragment::EndString)) {
            None
        } else {
            Some(room - used)
        };
        *chunk = &chunk[used..];
        if result.is_none() && !chunk.is_empty() {
            return Err(Error {
                kind: Kind::Token,
                offset: self.reader.offset,
            });
        }
        Ok(result)
    }

    fn scalar<'s>(
        carry: &'s mut [u8; 12],
        used: &mut usize,
        bytes: &[u8],
        start: usize,
    ) -> Result<(usize, Option<Fragment<'s>>), Error> {
        let old = *used;
        let origin = start - old;
        let available = bytes.len().min(carry.len() - old);
        carry[old..old + available].copy_from_slice(&bytes[..available]);
        let total = old + available;
        let width = match carry[0] {
            b'\\' => {
                let mut at = 1;
                match read::escape(&carry[..total], &mut at) {
                    Ok(ch) => {
                        *used = 0;
                        return Ok((at - old, Some(Fragment::Text(ch.encode_utf8(carry)))));
                    }
                    Err(e) if e.offset == total && total < carry.len() => {
                        *used = total;
                        return Ok((available, None));
                    }
                    Err(e) => {
                        return Err(Error {
                            offset: origin + e.offset,
                            ..e
                        });
                    }
                }
            }
            0xc2..=0xdf => 2,
            0xe0..=0xef => 3,
            _ => 4,
        };
        if total < width {
            if let Err(e) = core::str::from_utf8(&carry[..total])
                && e.error_len().is_some()
            {
                return Err(Error {
                    kind: Kind::Utf8,
                    offset: origin,
                });
            }
            *used = total;
            return Ok((available, None));
        }
        *used = 0;
        Ok((
            width - old,
            Some(Fragment::Text(utf8(&carry[..width], origin)?)),
        ))
    }
}
