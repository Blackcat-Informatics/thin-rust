// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use super::{Error, Event, Kind, Limits, Reader, read::State, stack::Stack};
use alloc::{string::String, vec::Vec};
use core::mem;
use thin_rust_byte_search::{find_byte, find_byte2};

/// Read one document from arbitrary byte chunks. Borrow complete tokens
/// from the current chunk and reuse storage for split tokens and escapes.
/// Discard the reader after any error.
#[derive(Debug)]
pub struct StreamReader {
    limits: Limits,
    max_token: usize,
    offset: usize,
    started: bool,
    stack: Stack<State, 16>,
    pending: Vec<u8>,
    escaped: bool,
    complete: bool,
    decoded: String,
}

impl StreamReader {
    /// Limit total input, depth and decoded escapes as for [`Reader`].
    /// Bound each encoded token separately, including string quotes.
    #[must_use]
    pub fn new(limits: Limits, max_token: usize) -> Self {
        Self {
            limits,
            max_token,
            offset: 0,
            started: false,
            stack: Stack::default(),
            pending: Vec::new(),
            escaped: false,
            complete: false,
            decoded: String::new(),
        }
    }

    /// Bytes consumed from all chunks, including an unfinished token.
    #[must_use]
    pub const fn position(&self) -> usize {
        self.offset
    }

    /// Heap capacity for split tokens, decoded escapes and excess depth.
    #[must_use]
    pub fn retained_bytes(&self) -> usize {
        self.pending.capacity() + self.decoded.capacity() + self.stack.heap_bytes()
    }

    /// Advance the chunk past one event. Repeat until `None` requests a
    /// new chunk. At end of input call [`Self::finish`] for the last event.
    ///
    /// # Errors
    /// Return a grammar, encoding or resource error at a document byte offset.
    pub fn next_event<'s, 'a: 's>(
        &'s mut self,
        chunk: &mut &'a [u8],
    ) -> Result<Option<Event<'s>>, Error> {
        self.reset_token();
        if chunk.len() > self.limits.input - self.offset {
            return Err(Error {
                kind: Kind::Input,
                offset: self.limits.input,
            });
        }
        if self.pending.is_empty() {
            while let Some((&byte, rest)) = chunk.split_first() {
                match byte {
                    b' ' | b'\t' | b'\n' | b'\r' => (),
                    b',' | b':' => {
                        let Some(top) = self.stack.last_mut() else {
                            return Err(Error {
                                kind: Kind::Syntax,
                                offset: self.offset,
                            });
                        };
                        *top = match (*top, byte) {
                            (State::Colon, b':') => State::ObjectValue,
                            (State::AfterObject, b',') => State::Key,
                            (State::AfterArray, b',') => State::ArrayValue,
                            _ => {
                                return Err(Error {
                                    kind: Kind::Syntax,
                                    offset: self.offset,
                                });
                            }
                        };
                    }
                    _ => break,
                }
                self.offset += 1;
                *chunk = rest;
            }
        }
        if chunk.is_empty() {
            return Ok(None);
        }
        let buffered = self.pending.len();
        let start = self.offset - buffered;
        let first = self.pending.first().copied().unwrap_or(chunk[0]);
        let room = self.max_token - buffered;
        let window = &chunk[..chunk.len().min(room.saturating_add(1))];
        let end = boundary(first, buffered, window, &mut self.escaped);
        let used = end.unwrap_or(window.len());
        if used > room {
            return Err(Error {
                kind: Kind::Token,
                offset: start + self.max_token,
            });
        }
        let (part, rest) = chunk.split_at(used);
        self.offset += used;
        *chunk = rest;
        let token = if buffered == 0 && end.is_some() {
            part
        } else {
            append(&mut self.pending, part).map_err(|e| Error {
                offset: start + e.offset,
                ..e
            })?;
            if end.is_none() {
                return Ok(None);
            }
            self.pending.as_slice()
        };
        let event = parse(
            token,
            start,
            self.limits,
            &mut self.stack,
            &mut self.started,
            &mut self.decoded,
        )?;
        // A split token can be borrowed by the event until the next call.
        self.complete = true;
        Ok(Some(event))
    }

    /// Check the complete document and yield a final undelimited number.
    /// Call once after exhausting the last chunk. Do not use the reader again.
    ///
    /// # Errors
    /// Refuse empty, incomplete or malformed documents and exhausted limits.
    pub fn finish(&mut self) -> Result<Option<Event<'_>>, Error> {
        self.reset_token();
        let last = if self.pending.is_empty() {
            None
        } else {
            Some(parse(
                &self.pending,
                self.offset - self.pending.len(),
                self.limits,
                &mut self.stack,
                &mut self.started,
                &mut self.decoded,
            )?)
        };
        if !self.started || !self.stack.is_empty() {
            return Err(Error {
                kind: Kind::Syntax,
                offset: self.offset,
            });
        }
        Ok(last)
    }

    fn reset_token(&mut self) {
        if self.complete {
            self.pending.clear();
            self.escaped = false;
            self.complete = false;
        }
    }
}

// Locate a token boundary without interpreting its contents. Only scan
// newly supplied bytes. The ordinary document parser checks the grammar.
#[inline]
fn boundary(first: u8, buffered: usize, bytes: &[u8], escaped: &mut bool) -> Option<usize> {
    match first {
        b'"' => {
            let mut at = usize::from(buffered == 0);
            if *escaped {
                at += 1;
                *escaped = false;
            }
            while at < bytes.len() {
                at += find_byte2(&bytes[at..], b'"', b'\\')?;
                if bytes[at] == b'"' {
                    return Some(at + 1);
                }
                at += 2;
            }
            *escaped = at > bytes.len();
            None
        }
        b'-' | b'0'..=b'9' => bytes
            .iter()
            .position(|b| !matches!(b, b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E')),
        _ => {
            let len = match first {
                b't' | b'n' | 0xf0..=0xf4 => 4,
                b'f' => 5,
                // Preserve a complete non-ASCII scalar so a valid encoding
                // in an invalid position is reported as a grammar error.
                0xc2..=0xdf => 2,
                0xe0..=0xef => 3,
                _ => 1,
            };
            let need = len - buffered;
            if matches!(first, b't' | b'n' | b'f')
                && let Some(i) = bytes[..need.min(bytes.len())]
                    .iter()
                    .position(|b| !b.is_ascii())
            {
                // A non-ASCII byte cannot continue an ASCII literal.
                return Some(i);
            }
            (bytes.len() >= need).then_some(need)
        }
    }
}

#[inline]
fn parse<'a>(
    bytes: &'a [u8],
    start: usize,
    limits: Limits,
    stack: &mut Stack<State, 16>,
    started: &mut bool,
    decoded: &'a mut String,
) -> Result<Event<'a>, Error> {
    let absolute = |e: Error| Error {
        kind: e.kind,
        offset: start + e.offset,
    };
    let mut reader = Reader::new(bytes, limits).map_err(absolute)?;
    reader.started = *started;
    reader.stack = mem::take(stack);
    let event = reader.next_event_into(decoded).map_err(absolute)?;
    if reader.position() != bytes.len() {
        return Err(Error {
            kind: Kind::Syntax,
            offset: start + reader.position(),
        });
    }
    *started = reader.started;
    *stack = reader.stack;
    event.ok_or(Error {
        kind: Kind::Syntax,
        offset: start,
    })
}

fn append(buf: &mut Vec<u8>, bytes: &[u8]) -> Result<(), Error> {
    buf.try_reserve(bytes.len()).map_err(|_allocation| Error {
        kind: Kind::Allocation,
        offset: buf.len(),
    })?;
    buf.extend_from_slice(bytes);
    Ok(())
}

/// Read UTF-8 JSON Lines from arbitrary chunks. Each LF ends a record.
/// A preceding CR counts as JSON whitespace. An empty stream has no records.
/// Validate each returned reader through EOF before accepting the record.
#[derive(Debug)]
pub struct JsonLines {
    limits: Limits,
    pending: Vec<u8>,
    complete: bool,
    line: u64,
}

impl JsonLines {
    /// Apply the limits independently to each record, excluding the LF.
    #[must_use]
    pub const fn new(limits: Limits) -> Self {
        Self {
            limits,
            pending: Vec::new(),
            complete: false,
            line: 0,
        }
    }

    /// One-based number of the last record begun, zero before input.
    #[must_use]
    pub const fn line(&self) -> u64 {
        self.line
    }

    /// Heap bytes reserved for records split across chunks.
    #[must_use]
    pub const fn retained_bytes(&self) -> usize {
        self.pending.capacity()
    }

    /// Advance the chunk through one LF and lend a reader for that record.
    /// On `None` supply another chunk or call [`Self::finish`] at EOF.
    /// Check the returned reader for grammar errors, including blank lines.
    ///
    /// # Errors
    /// Refuse invalid UTF-8, oversized records, line count overflow or failed
    /// reservations. Offsets are relative to the current line. Stop on error.
    pub fn next_record<'s, 'a: 's>(
        &'s mut self,
        chunk: &mut &'a [u8],
    ) -> Result<Option<Reader<'s>>, Error> {
        if self.complete {
            self.pending.clear();
            self.complete = false;
        }
        if chunk.is_empty() {
            return Ok(None);
        }
        if self.pending.is_empty() {
            self.line = self.line.checked_add(1).ok_or(Error {
                kind: Kind::Input,
                offset: 0,
            })?;
        }
        let room = self.limits.input - self.pending.len();
        let end = find_byte(&chunk[..chunk.len().min(room.saturating_add(1))], b'\n');
        if end.is_none() && chunk.len() > room {
            return Err(Error {
                kind: Kind::Input,
                offset: self.limits.input,
            });
        }
        let (part, rest) = chunk.split_at(end.unwrap_or(chunk.len()));
        let Some((_, tail)) = rest.split_first() else {
            append(&mut self.pending, part)?;
            *chunk = rest;
            return Ok(None);
        };
        *chunk = tail;
        let record = if self.pending.is_empty() {
            part
        } else {
            append(&mut self.pending, part)?;
            self.complete = true;
            &self.pending
        };
        Reader::new(record, self.limits).map(Some)
    }

    /// Return the last record without a terminating LF, if present.
    /// Call once at EOF and validate any returned reader.
    ///
    /// # Errors
    /// Refuse invalid UTF-8 at a record-relative byte offset.
    pub fn finish(&mut self) -> Result<Option<Reader<'_>>, Error> {
        if self.pending.is_empty() || self.complete {
            return Ok(None);
        }
        self.complete = true;
        Reader::new(&self.pending, self.limits).map(Some)
    }
}
