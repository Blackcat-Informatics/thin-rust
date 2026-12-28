// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Field and record boundaries in a borrowed input.

use crate::{Dialect, End, Error, Kind, Limits, MARK, Mark, Width};
use core::ops::Range;

/// Counts for all records consumed successfully.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Summary {
    /// Number of completed records, including a final unterminated record.
    pub records: usize,
    /// Shared width, or none for an empty input or unequal widths.
    pub width: Option<usize>,
}

/// One validated field. Its range excludes the following delimiter or ending.
#[derive(Clone, Debug)]
pub struct Field<'a> {
    raw: &'a str,
    start: usize,
    end: End,
    quote: u8,
    quoted: bool,
    pairs: usize,
    null: bool,
}

impl<'a> Field<'a> {
    /// The input spelling, with any enclosing and doubled quotes.
    #[must_use]
    pub const fn raw(&self) -> &'a str {
        self.raw
    }

    /// Original half-open byte range, including enclosing quotes.
    #[must_use]
    pub fn range(&self) -> Range<usize> {
        self.start..self.start + self.raw.len()
    }

    /// The delimiter or ending immediately after this field.
    #[must_use]
    pub const fn end(&self) -> End {
        self.end
    }

    /// Whether this field has enclosing quotes.
    #[must_use]
    pub const fn quoted(&self) -> bool {
        self.quoted
    }

    /// Whether this is the bare null spelling of the dialect.
    #[must_use]
    pub const fn is_null(&self) -> bool {
        self.null
    }

    #[inline]
    fn interior(&self) -> &'a str {
        if self.quoted {
            // The scanner has consumed a complete pair of ASCII quotes.
            let (_, rest) = self.raw.split_at(1);
            rest.split_at(rest.len() - 1).0
        } else {
            self.raw
        }
    }

    /// Decoded size in bytes, zero for a null.
    #[must_use]
    #[inline]
    pub fn len(&self) -> usize {
        if self.null {
            0
        } else {
            self.raw.len() - 2 * usize::from(self.quoted) - self.pairs
        }
    }

    /// Whether the decoded value occupies zero bytes. Use [`Self::is_null`]
    /// to distinguish missing and present empty values.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Required space for [`Self::decode`]. Zero unless a quote is doubled.
    #[must_use]
    #[inline]
    pub fn scratch_len(&self) -> usize {
        if self.pairs == 0 { 0 } else { self.len() }
    }

    /// Return the decoded value, borrowing the input where possible. A null
    /// is returned as `None`. Reuse the scratch after consuming the value.
    ///
    /// # Errors
    /// [`Kind::Space`] leaves the destination untouched. [`Kind::Utf8`] reports
    /// invalid output if the collapsed text fails UTF-8 validation.
    #[inline]
    pub fn decode<'b>(&self, scratch: &'b mut [u8]) -> Result<Option<&'b str>, Error>
    where
        'a: 'b,
    {
        if self.null {
            return Ok(None);
        }
        let body = self.interior();
        if self.pairs == 0 {
            return Ok(Some(body));
        }
        self.unescape(body, scratch).map(Some)
    }

    fn unescape<'b>(&self, body: &str, scratch: &'b mut [u8]) -> Result<&'b str, Error> {
        let needed = body.len() - self.pairs;
        let size = scratch.len();
        let dst = scratch
            .get_mut(..needed)
            .ok_or(Error::at(Kind::Space { needed }, size))?;
        let mut written = 0;
        let mut source = body.as_bytes();
        while let Some(at) = source.iter().position(|&b| b == self.quote) {
            let n = at + 1;
            dst[written..written + n].copy_from_slice(&source[..n]);
            written += n;
            source = &source[n + 1..];
        }
        dst[written..].copy_from_slice(source);
        core::str::from_utf8(dst).map_err(|e| Error::at(Kind::Utf8, e.valid_up_to()))
    }
}

/// One pass over an input buffer. A refusal stops the reader. Treat fields
/// as provisional until the complete input has been accepted.
#[derive(Debug)]
pub struct Reader<'a> {
    input: &'a [u8],
    dialect: Dialect,
    controls: [bool; 256],
    limits: Limits,
    width: Width,
    at: usize,
    record: usize,
    count: usize,
    summary: Summary,
    failure: Option<Error>,
}

impl<'a> Reader<'a> {
    /// Open a stream. Empty input, including a consumed mark alone, has no records.
    /// A final delimiter gives a final empty field.
    ///
    /// # Errors
    /// Refuse invalid controls or a leading mark when the dialect forbids it.
    #[inline]
    pub fn new(
        input: &'a [u8],
        dialect: Dialect,
        limits: Limits,
        width: Width,
    ) -> Result<Self, Error> {
        dialect.check()?;
        let at = if input.starts_with(MARK) {
            match dialect.mark {
                Mark::Reject => return Err(Error::at(Kind::Mark, 0)),
                Mark::Strip => MARK.len(),
                Mark::Keep => 0,
            }
        } else {
            0
        };
        let mut controls = [false; 256];
        for byte in [dialect.delimiter, dialect.quote, b'\r', b'\n'] {
            controls[usize::from(byte)] = true;
        }
        Ok(Self {
            input,
            dialect,
            controls,
            limits,
            width,
            at,
            record: at,
            count: 0,
            summary: Summary::default(),
            failure: None,
        })
    }

    /// Counts only when all input was accepted. A failure or a pending
    /// empty field leaves the summary unavailable.
    #[must_use]
    #[inline]
    pub fn summary(&self) -> Option<Summary> {
        (self.failure.is_none() && self.at == self.input.len() && self.count == 0)
            .then_some(self.summary)
    }

    /// Return one field with its following delimiter or ending, or none at
    /// the end of the stream.
    ///
    /// # Errors
    /// Check the count limits, scan the spelling within the byte limits,
    /// check the ending, then validate UTF-8 and the record width. A later
    /// call returns the same error. The reported position can follow an
    /// invalid byte if the spelling or ending failed first.
    #[inline]
    pub fn next_field(&mut self) -> Result<Option<Field<'a>>, Error> {
        self.next_with(|| false)
    }

    /// Read a field, polling `stop` before each field and during long scans.
    ///
    /// # Errors
    /// As [`Self::next_field`], and [`Kind::Cancelled`] when `stop` returns true.
    #[inline]
    pub fn next_with(
        &mut self,
        mut stop: impl FnMut() -> bool,
    ) -> Result<Option<Field<'a>>, Error> {
        if let Some(error) = self.failure {
            return Err(error);
        }
        if self.at == self.input.len() && self.count == 0 {
            return Ok(None);
        }
        let result = self.take(&mut stop);
        if let Err(error) = result {
            self.failure = Some(error);
        }
        result.map(Some)
    }

    #[inline]
    fn take(&mut self, stop: &mut impl FnMut() -> bool) -> Result<Field<'a>, Error> {
        let start = self.at;
        if stop() {
            return Err(Error::at(Kind::Cancelled, start));
        }
        if self.summary.records >= self.limits.records {
            return Err(Error::at(Kind::Records, start));
        }
        if self.count >= self.limits.fields {
            return Err(Error::at(Kind::Fields, start));
        }
        let d = self.dialect;
        let record_limit = self.record.saturating_add(self.limits.record_bytes);
        let field_limit = start.saturating_add(self.limits.field_bytes);
        let ceiling = field_limit.min(record_limit);
        let bound = if record_limit < field_limit {
            Kind::RecordBytes
        } else {
            Kind::FieldBytes
        };
        let quoted = self.input.get(self.at) == Some(&d.quote);
        let (at, pairs) = self.scan(quoted, ceiling, bound, stop)?;
        let end = match self.input.get(at) {
            None => End::Eof,
            Some(&b) if b == d.delimiter => {
                if at == record_limit {
                    return Err(Error::at(Kind::RecordBytes, at));
                }
                End::Delimiter
            }
            Some(b'\n') => End::Lf,
            Some(b'\r') if self.input.get(at + 1) == Some(&b'\n') => End::CrLf,
            Some(b'\r') => End::Cr,
            _ => return Err(Error::at(Kind::Quote, at)),
        };
        if !d.endings.allows(end) {
            return Err(Error::at(Kind::Ending, at));
        }
        let raw = core::str::from_utf8(&self.input[start..at])
            .map_err(|e| Error::at(Kind::Utf8, start + e.valid_up_to()))?;
        let null = d.null.matches(raw.as_bytes());
        self.at = at + d.suffix(end).len();
        self.count += 1;
        self.complete(end, at)?;
        Ok(Field {
            raw,
            start,
            end,
            quote: d.quote,
            quoted,
            pairs,
            null,
        })
    }

    #[inline]
    fn complete(&mut self, end: End, at: usize) -> Result<(), Error> {
        let expected = match self.width {
            Width::Any => None,
            Width::First => self.summary.width,
            Width::Fixed(n) => Some(n),
        };
        let more = end == End::Delimiter;
        if expected.is_some_and(|n| {
            if more {
                self.count >= n
            } else {
                self.count != n
            }
        }) {
            return Err(Error::at(Kind::Width, at));
        }
        if !more {
            if self.summary.records == 0 {
                self.summary.width = Some(self.count);
            } else if self.summary.width != Some(self.count) {
                self.summary.width = None;
            }
            self.summary.records += 1;
            self.count = 0;
            self.record = self.at;
        }
        Ok(())
    }

    #[inline]
    fn scan(
        &self,
        quoted: bool,
        ceiling: usize,
        bound: Kind,
        stop: &mut impl FnMut() -> bool,
    ) -> Result<(usize, usize), Error> {
        let d = self.dialect;
        let mut pos = self.at + usize::from(quoted);
        let mut pairs = 0;
        let last = ceiling.min(self.input.len());
        let mut cut = pos.saturating_add(32 * 1024).min(last);
        while pos < last {
            let rest = &self.input[pos..cut];
            if quoted {
                if let Some(n) = rest.iter().position(|&b| b == d.quote) {
                    pos += n + 1;
                    if self.input.get(pos) != Some(&d.quote) {
                        return Ok((pos, pairs));
                    }
                    pairs += 1;
                    pos += 1;
                } else {
                    pos = cut;
                }
            } else if let Some(n) = rest.iter().position(|&b| self.controls[usize::from(b)]) {
                return Ok((pos + n, 0));
            } else {
                pos = cut;
            }
            if pos >= cut && pos < last {
                if stop() {
                    return Err(Error::at(Kind::Cancelled, pos));
                }
                cut = pos.saturating_add(32 * 1024).min(last);
            }
        }
        if pos > ceiling
            || (pos < self.input.len()
                && (quoted || ![d.delimiter, b'\r', b'\n'].contains(&self.input[pos])))
        {
            return Err(Error::at(bound, ceiling));
        }
        if quoted {
            return Err(Error::at(Kind::Quote, pos));
        }
        Ok((pos, 0))
    }
}
