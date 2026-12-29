// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use super::{
    Error, Event, Kind, Limits, Reader,
    read::{self, Decode, Grammar},
};
use alloc::{borrow::Cow, string::String, vec::Vec};
use core::num::NonZeroUsize;
mod fragment;
pub use fragment::{Fragment, FragmentReader};
use thin_rust_byte_search::{find_byte, find_byte2};

/// Read one document from arbitrary byte chunks. Borrow complete tokens
/// from the current chunk and reuse storage for split tokens and escapes.
/// Discard the reader after any error.
#[derive(Debug)]
pub struct StreamReader {
    limits: Limits,
    max_token: usize,
    offset: usize,
    grammar: Grammar,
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
            grammar: Grammar::default(),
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
        self.pending.capacity() + self.decoded.capacity() + self.grammar.stack.heap_bytes()
    }

    /// Advance the chunk past one event. Repeat until `None` requests a
    /// new chunk. At end of input call [`Self::finish`] for the last event.
    ///
    /// # Errors
    /// Return a grammar, encoding or resource error at a document byte offset.
    #[inline]
    pub fn next_event<'s, 'a: 's>(
        &'s mut self,
        chunk: &mut &'a [u8],
    ) -> Result<Option<Event<'s>>, Error> {
        self.prefix(chunk)?;
        self.token(chunk)
    }

    /// Consume a chunk in one call, lending each complete event to the
    /// visitor. Call [`Self::finish`] at EOF to obtain any final number.
    ///
    /// # Errors
    /// Stop at the first parser or visitor error. Earlier calls to the
    /// visitor remain visible. Discard the reader after a failure.
    #[inline]
    pub fn visit_chunk(
        &mut self,
        mut chunk: &[u8],
        mut visit: impl FnMut(Event<'_>) -> Result<(), Error>,
    ) -> Result<(), Error> {
        while let Some(event) = self.next_event(&mut chunk)? {
            visit(event)?;
        }
        Ok(())
    }

    #[inline]
    fn prefix(&mut self, chunk: &mut &[u8]) -> Result<(), Error> {
        self.reset_token();
        self.check_input(chunk.len())?;
        if self.pending.is_empty() {
            while let Some((&byte, rest)) = chunk.split_first() {
                match byte {
                    b' ' | b'\t' | b'\n' | b'\r' => (),
                    b',' | b':' => self.grammar.separator(byte, self.offset)?,
                    _ => break,
                }
                self.offset += 1;
                *chunk = rest;
            }
        }
        Ok(())
    }

    fn check_input(&self, len: usize) -> Result<(), Error> {
        if len > self.limits.input - self.offset {
            return Err(Error {
                kind: Kind::Input,
                offset: self.limits.input,
            });
        }
        Ok(())
    }

    #[inline]
    fn token<'s, 'a: 's>(&'s mut self, chunk: &mut &'a [u8]) -> Result<Option<Event<'s>>, Error> {
        let Some(&first) = chunk.first() else {
            return Ok(None);
        };
        if self.pending.is_empty() && self.max_token != 0 {
            let window = &chunk[..chunk.len().min(self.max_token.saturating_add(1))];
            let fast = match first {
                b'[' | b']' | b'{' | b'}' => Some((1, read::structural(first))),
                b'n' if window.starts_with(b"null") => Some((4, Event::Null)),
                b't' if window.starts_with(b"true") => Some((4, Event::Bool(true))),
                b'f' if window.starts_with(b"false") => Some((5, Event::Bool(false))),
                b'"' => {
                    let i = 1 + read::plain_len(&window[1..]);
                    if i < self.max_token && window.get(i) == Some(&b'"') {
                        let text = utf8(&window[1..i], self.offset + 1)?;
                        Some((i + 1, Event::String(Cow::Borrowed(text))))
                    } else {
                        None
                    }
                }
                b'-' | b'0'..=b'9' => {
                    let mut end = 0;
                    if read::number(window, &mut end).is_some()
                        && window.get(end).is_some_and(|&byte| !numeric(byte))
                    {
                        Some((end, Event::Number(utf8(&window[..end], self.offset)?)))
                    } else {
                        None
                    }
                }
                _ => None,
            };
            if let Some((used, event)) = fast {
                if used > self.max_token {
                    return Err(Error {
                        kind: Kind::Token,
                        offset: self.offset + self.max_token,
                    });
                }
                let key = self.grammar.begin(first, self.offset, self.limits.depth)?;
                self.offset += used;
                *chunk = &chunk[used..];
                return Ok(Some(as_key(event, key)));
            }
        }
        self.split(chunk)
    }

    fn split<'s, 'a: 's>(&'s mut self, chunk: &mut &'a [u8]) -> Result<Option<Event<'s>>, Error> {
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
            &mut self.grammar,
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
                &mut self.grammar,
                &mut self.decoded,
            )?)
        };
        if !self.grammar.complete() {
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

// A malformed numeric run must be checked as a whole even if the
// contiguous prefix would by itself form a complete number.
fn numeric(byte: u8) -> bool {
    matches!(byte, b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E')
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
        b'-' | b'0'..=b'9' => bytes.iter().position(|b| !numeric(*b)),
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

fn utf8(bytes: &[u8], start: usize) -> Result<&str, Error> {
    core::str::from_utf8(bytes).map_err(|e| Error {
        kind: Kind::Utf8,
        offset: start + e.valid_up_to(),
    })
}

fn as_key(event: Event<'_>, key: bool) -> Event<'_> {
    match event {
        Event::String(value) if key => Event::Key(value),
        other => other,
    }
}

fn parse<'a>(
    bytes: &'a [u8],
    start: usize,
    limits: Limits,
    grammar: &mut Grammar,
    decoded: &'a mut String,
) -> Result<Event<'a>, Error> {
    let source = utf8(bytes, start)?;
    let syntax = |i| Error {
        kind: Kind::Syntax,
        offset: start + i,
    };
    let first = *bytes.first().ok_or_else(|| syntax(0))?;
    let key = grammar.begin(first, start, limits.depth)?;
    match first {
        b'"' => {
            let mut at = 0;
            let (value, _) = read::string(source, &mut at, Decode::Reuse(decoded), limits.work)
                .map_err(|e| Error {
                    offset: start + e.offset,
                    ..e
                })?;
            Ok(as_key(Event::String(value), key))
        }
        b'-' | b'0'..=b'9' => {
            let mut at = 0;
            if read::number(bytes, &mut at).is_none() || at != bytes.len() {
                return Err(syntax(at));
            }
            Ok(Event::Number(source))
        }
        b'n' | b't' | b'f' => {
            let (word, event) = match first {
                b'n' => ("null", Event::Null),
                b't' => ("true", Event::Bool(true)),
                _ => ("false", Event::Bool(false)),
            };
            if source != word {
                return Err(syntax(
                    bytes
                        .iter()
                        .zip(word.bytes())
                        .take_while(|(a, b)| **a == *b)
                        .count(),
                ));
            }
            Ok(event)
        }
        _ => Err(syntax(0)),
    }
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
    /// Split a complete JSON Lines buffer into at most `workers` borrowed
    /// ranges for independent processing. Cut only after LF, keeping CRLF
    /// and blank lines intact. A final unterminated line belongs to the
    /// last range. Empty input produces no ranges. The host schedules work.
    /// Each pair gives the absolute byte offset and the corresponding bytes.
    pub fn partitions(
        mut input: &[u8],
        workers: NonZeroUsize,
    ) -> impl Iterator<Item = (usize, &[u8])> {
        let target = input.len().div_ceil(workers.get());
        let mut offset = 0;
        core::iter::from_fn(move || {
            if input.is_empty() {
                return None;
            }
            let end = if input.len() <= target {
                input.len()
            } else {
                find_byte(&input[target - 1..], b'\n').map_or(input.len(), |i| target + i)
            };
            let (part, rest) = input.split_at(end);
            let start = offset;
            offset += end;
            input = rest;
            Some((start, part))
        })
    }

    /// Visit all records in a complete buffer or one of [`Self::partitions`].
    /// Pass the record start in bytes and a cursor to the visitor. Check the
    /// unread suffix of each record. Use the partition start as `base`.
    ///
    /// # Errors
    /// Return the first parser or visitor error with the record start added
    /// to its local offset. Refuse an overflowing range with [`Kind::Input`].
    pub fn visit_records<'a>(
        input: &'a [u8],
        base: usize,
        limits: Limits,
        mut visit: impl FnMut(usize, &mut Reader<'a>) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let mut rest = input;
        let mut start = base;
        base.checked_add(input.len()).ok_or(Error {
            kind: Kind::Input,
            offset: usize::MAX,
        })?;
        while !rest.is_empty() {
            let end = find_byte(
                &rest[..rest.len().min(limits.input.saturating_add(1))],
                b'\n',
            )
            .unwrap_or(rest.len());
            let record = &rest[..end];
            let result = Reader::new(record, limits).and_then(|mut reader| {
                visit(start, &mut reader)?;
                reader.finish()
            });
            result.map_err(|e| Error {
                kind: e.kind,
                offset: start.saturating_add(e.offset),
            })?;
            let consumed = end + usize::from(end < rest.len());
            start += consumed;
            rest = &rest[consumed..];
        }
        Ok(())
    }

    /// Visit a complete JSON Lines buffer on up to `workers` threads,
    /// including the caller. Each visitor receives the record byte offset
    /// and its reader as in [`Self::visit_records`]. Visits in different
    /// partitions can overlap and continue after another partition fails.
    /// All workers finish before return. Available on native hosts with
    /// the `std` feature.
    ///
    /// # Errors
    /// Return [`Kind::Worker`] or [`Kind::Allocation`] at the partition
    /// start if worker setup fails. Otherwise return the first parser or
    /// visitor error in input order with a buffer-relative offset.
    ///
    /// # Panics
    /// Propagate a panic from the visitor.
    #[cfg(all(feature = "std", not(target_family = "wasm")))]
    pub fn par_visit_records<'a>(
        input: &'a [u8],
        limits: Limits,
        workers: NonZeroUsize,
        visit: impl Fn(usize, &mut Reader<'a>) -> Result<(), Error> + Sync,
    ) -> Result<(), Error> {
        let mut parts = Self::partitions(input, workers);
        let Some((base, first)) = parts.next() else {
            return Ok(());
        };
        let visit = &visit;
        std::thread::scope(|scope| {
            let mut handles = Vec::new();
            for (offset, part) in parts {
                handles.try_reserve(1).map_err(|_allocation| Error {
                    kind: Kind::Allocation,
                    offset,
                })?;
                let handle = std::thread::Builder::new()
                    .spawn_scoped(scope, move || {
                        Self::visit_records(part, offset, limits, visit)
                    })
                    .map_err(|_spawn| Error {
                        kind: Kind::Worker,
                        offset,
                    })?;
                handles.push(handle);
            }
            let mut result = Self::visit_records(first, base, limits, visit);
            for handle in handles {
                let status = handle
                    .join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
                result = result.and(status);
            }
            result
        })
    }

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
