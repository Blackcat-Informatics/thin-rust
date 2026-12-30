// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Pieces of fields from a chunked input, in fixed storage.

use crate::{
    Dialect, End, Error, Kind, Limits, Null, Summary, Width,
    read::{Chunks, Records, Scan},
};
use core::{fmt, ops::Range};

/// Part of one field. The pieces of a field arrive in order and their raw
/// spellings join to [`Field::raw`](crate::Field::raw). Each text is a slice
/// of its raw spelling, and the texts join to the decoded value.
///
/// The borrow ends with the visitor call. Copy what must outlive it.
#[derive(Clone, Copy, Debug)]
pub struct Fragment<'a> {
    raw: &'a str,
    text: &'a str,
    start: usize,
    first: bool,
    quoted: bool,
    null: bool,
    end: Option<End>,
}

impl<'a> Fragment<'a> {
    /// This part of the input spelling, with any quotes. It can be empty in
    /// the last fragment of a field.
    #[must_use]
    pub const fn raw(&self) -> &'a str {
        self.raw
    }

    /// This part of the decoded value. It is empty for a null and for a
    /// fragment that holds only an enclosing quote.
    #[must_use]
    pub const fn text(&self) -> &'a str {
        self.text
    }

    /// Half-open byte range of [`Self::raw`] in the whole input.
    #[must_use]
    pub const fn range(&self) -> Range<usize> {
        self.start..self.start + self.raw.len()
    }

    /// Whether this fragment starts a field.
    #[must_use]
    pub const fn is_first(&self) -> bool {
        self.first
    }

    /// The delimiter or ending after the field, in its last fragment only.
    /// Every field has exactly one last fragment.
    #[must_use]
    pub const fn end(&self) -> Option<End> {
        self.end
    }

    /// Whether the field has enclosing quotes. Known from the first fragment.
    #[must_use]
    pub const fn quoted(&self) -> bool {
        self.quoted
    }

    /// Whether the field is the bare null spelling. A null arrives whole, in
    /// one fragment that is both first and last.
    #[must_use]
    pub const fn is_null(&self) -> bool {
        self.null
    }
}

/// A refused input, or the error of the visitor unchanged.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VisitError<E> {
    /// The reader refused the input or a stop was requested.
    Input(Error),
    /// The visitor returned an error.
    Visitor(E),
}

impl<E> From<Error> for VisitError<E> {
    fn from(error: Error) -> Self {
        Self::Input(error)
    }
}

impl<E> fmt::Display for VisitError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Input(_) => "the delimited input was refused",
            Self::Visitor(_) => "the visitor refused a fragment",
        })
    }
}

impl<E: core::error::Error + 'static> core::error::Error for VisitError<E> {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        Some(match self {
            Self::Input(error) => error,
            Self::Visitor(error) => error,
        })
    }
}

/// Read an input in arbitrary chunks and lend each field in pieces. The
/// reader keeps at most four bytes of input between calls, whatever the
/// length of a field. Use [`StreamReader`](crate::StreamReader) for whole fields.
///
/// A fragment ends at the end of a chunk, after a doubled quote, at the end of
/// a field or after bytes held from the previous chunk. A split character, an
/// undecided quote and a lone null marker are held. The number and size of the
/// fragments therefore depend on the chunks. The joined fields do not.
///
/// Fragments are provisional until [`Self::finish`] succeeds. A field can
/// fail after some of its fragments were delivered.
#[derive(Debug)]
pub struct FragmentReader {
    chunks: Chunks,
    pieces: Pieces,
    failure: Option<Error>,
}

impl FragmentReader {
    /// Open a stream.
    ///
    /// # Errors
    /// [`Kind::Dialect`] for invalid controls.
    pub fn new(dialect: Dialect, limits: Limits, width: Width) -> Result<Self, Error> {
        Ok(Self {
            chunks: Chunks::new(dialect, limits, width)?,
            pieces: Pieces::default(),
            failure: None,
        })
    }

    /// Accept a chunk and visit its fragments. Empty chunks do nothing.
    ///
    /// # Errors
    /// The refusals of [`StreamReader::feed`](crate::StreamReader::feed)
    /// except [`Kind::Space`], with the same kinds and offsets. A grammar or
    /// limit refusal in a field precedes its invalid UTF-8, so delivery stops
    /// before the fragment that holds an invalid byte, and the refusal follows at the end of the field.
    ///
    /// The first error ends delivery and persists for all later calls. After
    /// an error of the visitor, later calls report [`Kind::Cancelled`] at the
    /// start of the refused fragment.
    pub fn feed<E>(
        &mut self,
        input: &[u8],
        visit: impl FnMut(Fragment<'_>) -> Result<(), E>,
    ) -> Result<(), VisitError<E>> {
        self.feed_with(input, visit, || false)
    }

    /// As [`Self::feed`], polling before each field and during long scans.
    ///
    /// # Errors
    /// Those of [`Self::feed`] and [`Kind::Cancelled`] if `stop` returns true.
    pub fn feed_with<E>(
        &mut self,
        input: &[u8],
        mut visit: impl FnMut(Fragment<'_>) -> Result<(), E>,
        mut stop: impl FnMut() -> bool,
    ) -> Result<(), VisitError<E>> {
        if let Some(error) = self.failure {
            return Err(error.into());
        }
        if input.is_empty() {
            return Ok(());
        }
        self.accept(input, false, &mut visit, &mut stop)
    }

    /// End the input, visit any remaining fragment and return the final counts.
    ///
    /// # Errors
    /// Those of [`Self::feed`], including an unclosed quote or incomplete UTF-8.
    pub fn finish<E>(
        self,
        visit: impl FnMut(Fragment<'_>) -> Result<(), E>,
    ) -> Result<Summary, VisitError<E>> {
        self.finish_with(visit, || false)
    }

    /// As [`Self::finish`], polling before a final empty field.
    ///
    /// # Errors
    /// Those of [`Self::feed_with`].
    pub fn finish_with<E>(
        mut self,
        mut visit: impl FnMut(Fragment<'_>) -> Result<(), E>,
        mut stop: impl FnMut() -> bool,
    ) -> Result<Summary, VisitError<E>> {
        if let Some(error) = self.failure {
            return Err(error.into());
        }
        self.accept(&[], true, &mut visit, &mut stop)?;
        Ok(self.chunks.records.summary)
    }

    fn accept<E>(
        &mut self,
        input: &[u8],
        eof: bool,
        visit: &mut impl FnMut(Fragment<'_>) -> Result<(), E>,
        stop: &mut impl FnMut() -> bool,
    ) -> Result<(), VisitError<E>> {
        let pieces = &mut self.pieces;
        let mut reached = 0;
        let result = self
            .chunks
            .accept(input, eof, stop, &mut |records, scan, run, end| {
                if let Some(end) = end {
                    records.settle(end, records.at + scan.len)?;
                }
                let mut visit = |fragment: Fragment<'_>| {
                    reached = fragment.start;
                    visit(fragment).map_err(VisitError::Visitor)
                };
                let out = Output {
                    records,
                    scan,
                    end,
                    visit: &mut visit,
                };
                pieces.split(run, out)
            });
        self.failure = match &result {
            Ok(()) => None,
            Err(VisitError::Input(error)) => Some(*error),
            Err(VisitError::Visitor(_)) => Some(Error::at(Kind::Cancelled, reached)),
        };
        result
    }
}

/// The visitor with the current field.
struct Output<'r, V> {
    records: &'r mut Records,
    scan: &'r Scan,
    end: Option<End>,
    visit: &'r mut V,
}

impl<V> Output<'_, V> {
    /// Visit one fragment. The last one first completes the field.
    fn emit<E>(
        &mut self,
        raw: &str,
        text: Range<usize>,
        start: usize,
        last: bool,
    ) -> Result<(), VisitError<E>>
    where
        V: FnMut(Fragment<'_>) -> Result<(), VisitError<E>>,
    {
        let first = start == self.records.at;
        let null = last && first && self.records.dialect.null.matches(raw.as_bytes());
        let end = if last { self.end } else { None };
        if let Some(end) = end {
            self.records.complete(end, start + raw.len())?;
        }
        // The bounds lie next to ASCII quotes or at the ends of the raw text.
        let text = if null {
            ""
        } else {
            raw.split_at(text.end).0.split_at(text.start).1
        };
        (self.visit)(Fragment {
            raw,
            text,
            start,
            first,
            quoted: self.scan.quoted,
            null,
            end,
        })
    }
}

/// What a field holds back until its next byte: a split character, a quote
/// that closes the field or starts a pair, or a possible null marker.
#[derive(Debug, Default)]
struct Pieces {
    held: [u8; 4],
    len: usize,
    pairs: usize,
    invalid: Option<usize>,
}

/// Progress within a run.
enum Step {
    /// Bytes remain.
    More,
    /// The run is used up.
    Done,
    /// The character at this offset is invalid.
    Invalid(usize),
}

impl Pieces {
    fn hold(&mut self, bytes: &[u8]) {
        self.held[..bytes.len()].copy_from_slice(bytes);
        self.len = bytes.len();
    }

    /// Visit the fragments of a new run of the current field.
    fn split<E, V>(&mut self, run: &[u8], mut out: Output<'_, V>) -> Result<(), VisitError<E>>
    where
        V: FnMut(Fragment<'_>) -> Result<(), VisitError<E>>,
    {
        let end = out.end.is_some();
        if self.invalid.is_none() && (end || !run.is_empty()) {
            let mut run = run;
            let mut at = out.records.at + out.scan.len - run.len();
            let mut step = Step::More;
            if self.len > 0 {
                step = self.release(&mut run, &mut at, &mut out)?;
            }
            while matches!(step, Step::More) {
                step = self.advance(&mut run, &mut at, &mut out)?;
            }
            if let Step::Invalid(offset) = step {
                self.invalid = Some(offset);
            }
        }
        if end && let Some(offset) = core::mem::take(self).invalid {
            return Err(Error::at(Kind::Utf8, offset).into());
        }
        Ok(())
    }

    /// Resolve the held bytes with the start of the run.
    fn release<E, V>(
        &mut self,
        run: &mut &[u8],
        at: &mut usize,
        out: &mut Output<'_, V>,
    ) -> Result<Step, VisitError<E>>
    where
        V: FnMut(Fragment<'_>) -> Result<(), VisitError<E>>,
    {
        let start = *at - self.len;
        let quote = out.scan.quoted && self.held[0] == out.records.dialect.quote;
        if quote && let Some((&second, rest)) = run.split_first() {
            // The scanner reads past a quote only if another follows.
            self.held[1] = second;
            self.len = 2;
            self.pairs += 1;
            *run = rest;
            *at += 1;
        }
        loop {
            match core::str::from_utf8(&self.held[..self.len]) {
                Ok(raw) => {
                    let last = run.is_empty() && out.end.is_some() && (!quote || self.len == 1);
                    out.emit(raw, 0..raw.len() - usize::from(quote), start, last)?;
                    self.len = 0;
                    return Ok(if last { Step::Done } else { Step::More });
                }
                Err(error) if error.error_len().is_some() => return Ok(Step::Invalid(start)),
                Err(_) => {}
            }
            let Some((&byte, rest)) = run.split_first() else {
                return Ok(if out.end.is_some() {
                    Step::Invalid(start)
                } else {
                    Step::Done
                });
            };
            self.held[self.len] = byte;
            self.len += 1;
            *run = rest;
            *at += 1;
        }
    }

    /// Visit the next fragment that lies within the run.
    fn advance<E, V>(
        &mut self,
        run: &mut &[u8],
        at: &mut usize,
        out: &mut Output<'_, V>,
    ) -> Result<Step, VisitError<E>>
    where
        V: FnMut(Fragment<'_>) -> Result<(), VisitError<E>>,
    {
        let Dialect { quote, null, .. } = out.records.dialect;
        let (bytes, start, end) = (*run, *at, out.end.is_some());
        let opening = start == out.records.at;
        if !out.scan.quoted && opening && !end && matches!(null, Null::Marker(b) if bytes == [b]) {
            self.hold(bytes);
            return Ok(Step::Done);
        }
        let from = usize::from(out.scan.quoted && opening && !bytes.is_empty());
        // The scanner counts doubled quotes. Without another one, only the
        // last byte can be a quote, which closes the field or is undecided.
        let paired = if out.scan.pairs > self.pairs {
            bytes[from..].iter().position(|&b| b == quote)
        } else {
            None
        };
        if let Some(n) = paired {
            let n = from + n;
            let raw = match core::str::from_utf8(&bytes[..n + 2]) {
                Ok(raw) => raw,
                Err(error) => return Ok(Step::Invalid(start + error.valid_up_to())),
            };
            self.pairs += 1;
            *run = &bytes[n + 2..];
            *at += n + 2;
            out.emit(raw, from..n + 1, start, false)?;
            return Ok(if run.is_empty() {
                Step::Done
            } else {
                Step::More
            });
        }
        let closing = out.scan.quoted && bytes.len() > from && bytes.last() == Some(&quote);
        let undecided = closing && !end;
        let body = &bytes[..bytes.len() - usize::from(undecided)];
        let raw = match core::str::from_utf8(body) {
            Ok(raw) => raw,
            Err(error) => {
                let (valid, rest) = body.split_at(error.valid_up_to());
                if error.error_len().is_some() || end || undecided {
                    return Ok(Step::Invalid(start + valid.len()));
                }
                self.hold(rest);
                // This prefix has passed the check, so no error can follow.
                core::str::from_utf8(valid).unwrap_or_default()
            }
        };
        if undecided {
            self.hold(&[quote]);
        }
        if end || !raw.is_empty() {
            let to = raw.len() - usize::from(closing && end);
            out.emit(raw, from..to, start, end)?;
        }
        Ok(Step::Done)
    }
}
