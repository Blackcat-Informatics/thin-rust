// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Field and record boundaries in a borrowed input.

use crate::{Dialect, End, Error, Kind, Limits, MARK, Mark, Width};
use core::ops::Range;
use thin_rust_byte_search::{find_byte, find_byte2_or_below};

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
    records: Records,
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
        let mut records = Records::new(dialect, limits, width)?;
        if input.starts_with(MARK) {
            records.mark()?;
        }
        Ok(Self {
            input,
            records,
            failure: None,
        })
    }

    /// Counts only when all input was accepted. A failure or a pending
    /// empty field leaves the summary unavailable.
    #[must_use]
    #[inline]
    pub fn summary(&self) -> Option<Summary> {
        (self.failure.is_none() && self.records.at == self.input.len() && self.records.count == 0)
            .then_some(self.records.summary)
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
        if self.records.at == self.input.len() && self.records.count == 0 {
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
        let input = &self.input[self.records.at..];
        let mut scan = Scan::default();
        let end = self.records.scan(&mut scan, input, true, stop)?;
        self.records
            .field(&input[..scan.len], &scan, end.unwrap_or(End::Eof))
    }
}

/// State shared by the slice and chunk readers, with absolute stream positions.
#[derive(Debug)]
pub(crate) struct Records {
    pub(crate) dialect: Dialect,
    controls: [bool; 256],
    limits: Limits,
    width: Width,
    pub(crate) at: usize,
    record: usize,
    count: usize,
    pub(crate) summary: Summary,
}

/// Progress within one field. A final quote or CR needs another byte or EOF.
#[derive(Debug, Default)]
pub(crate) struct Scan {
    pub(crate) len: usize,
    pub(crate) quoted: bool,
    pub(crate) pairs: usize,
    pending_quote: bool,
    pending_cr: bool,
    poll: usize,
}

const POLL: usize = 32 * 1024;

/// Bytes examined one at a time before a block search. Most fields end here.
const PREFIX: usize = 32;

#[inline]
fn find_quote(text: &[u8], quote: u8) -> Option<usize> {
    let head = &text[..text.len().min(PREFIX)];
    match head.iter().position(|&b| b == quote) {
        None if text.len() > PREFIX => find_byte(&text[PREFIX..], quote).map(|n| PREFIX + n),
        found => found,
    }
}

impl Records {
    fn new(dialect: Dialect, limits: Limits, width: Width) -> Result<Self, Error> {
        dialect.check()?;
        let mut controls = [false; 256];
        for byte in [dialect.delimiter, dialect.quote, b'\r', b'\n'] {
            controls[usize::from(byte)] = true;
        }
        Ok(Self {
            dialect,
            controls,
            limits,
            width,
            at: 0,
            record: 0,
            count: 0,
            summary: Summary::default(),
        })
    }

    /// Find the first control byte of a bare field. Most fields end in the
    /// prefix, which stays inline.
    #[inline]
    fn find_control(&self, text: &[u8]) -> Option<usize> {
        let head = &text[..text.len().min(PREFIX)];
        match head.iter().position(|&b| self.controls[usize::from(b)]) {
            None if text.len() > PREFIX => self.find_far_control(text),
            found => found,
        }
    }

    /// Search past the prefix. The block search also stops at other bytes up
    /// to CR, so each candidate goes back to the table.
    #[inline(never)]
    fn find_far_control(&self, text: &[u8]) -> Option<usize> {
        let d = self.dialect;
        let mut at = PREFIX;
        loop {
            at += find_byte2_or_below(&text[at..], d.delimiter, d.quote, b'\r' + 1)?;
            let head = &text[at..text.len().min(at + PREFIX)];
            if let Some(n) = head.iter().position(|&b| self.controls[usize::from(b)]) {
                return Some(at + n);
            }
            at += head.len();
        }
    }

    fn mark(&mut self) -> Result<(), Error> {
        match self.dialect.mark {
            Mark::Reject => return Err(Error::at(Kind::Mark, 0)),
            Mark::Strip => {
                self.at = MARK.len();
                self.record = self.at;
            }
            Mark::Keep => {}
        }
        Ok(())
    }

    #[inline]
    fn field<'a>(&mut self, bytes: &'a [u8], scan: &Scan, end: End) -> Result<Field<'a>, Error> {
        let start = self.at;
        let at = start + bytes.len();
        let d = self.dialect;
        self.settle(end, at)?;
        let raw = core::str::from_utf8(bytes)
            .map_err(|e| Error::at(Kind::Utf8, start + e.valid_up_to()))?;
        self.complete(end, at)?;
        Ok(Field {
            raw,
            start,
            end,
            quote: d.quote,
            quoted: scan.quoted,
            pairs: scan.pairs,
            null: d.null.matches(bytes),
        })
    }

    /// Check the separator after a spelling that ends at `at`.
    #[inline]
    pub(crate) fn settle(&self, end: End, at: usize) -> Result<(), Error> {
        if end == End::Delimiter && at - self.record == self.limits.record_bytes {
            return Err(Error::at(Kind::RecordBytes, at));
        }
        if !self.dialect.endings.allows(end) {
            return Err(Error::at(Kind::Ending, at));
        }
        Ok(())
    }

    /// Count a field that ends at `at` and advance past its separator.
    #[inline]
    pub(crate) fn complete(&mut self, end: End, at: usize) -> Result<(), Error> {
        self.at = at + self.dialect.suffix(end).len();
        self.count += 1;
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
    fn begin(
        &self,
        scan: &mut Scan,
        input: &[u8],
        stop: &mut impl FnMut() -> bool,
    ) -> Result<(), Error> {
        if stop() {
            return Err(Error::at(Kind::Cancelled, self.at));
        }
        if self.summary.records >= self.limits.records {
            return Err(Error::at(Kind::Records, self.at));
        }
        if self.count >= self.limits.fields {
            return Err(Error::at(Kind::Fields, self.at));
        }
        scan.quoted = input.first() == Some(&self.dialect.quote);
        scan.len = usize::from(scan.quoted);
        scan.poll = scan.len + POLL;
        Ok(())
    }

    /// Consume only the new bytes. A missing ending needs another chunk.
    #[inline]
    fn scan(
        &self,
        scan: &mut Scan,
        input: &[u8],
        eof: bool,
        stop: &mut impl FnMut() -> bool,
    ) -> Result<Option<End>, Error> {
        if scan.pending_cr {
            return Ok(Some(if input.first() == Some(&b'\n') {
                End::CrLf
            } else {
                End::Cr
            }));
        }
        let base = scan.len;
        if base == 0 {
            self.begin(scan, input, stop)?;
        }
        let record = self.limits.record_bytes - (self.at - self.record);
        let ceiling = self.limits.field_bytes.min(record);
        let bound = if record < self.limits.field_bytes {
            Kind::RecordBytes
        } else {
            Kind::FieldBytes
        };
        let available = base + input.len();
        let last = ceiling.min(available);
        let d = self.dialect;
        loop {
            if scan.pending_quote {
                if scan.len == available && !eof {
                    return Ok(None);
                }
                if input.get(scan.len - base) != Some(&d.quote) {
                    break;
                }
                scan.pending_quote = false;
                scan.len += 1;
                scan.pairs += 1;
            }
            if scan.len >= last {
                if scan.len > ceiling
                    || (scan.len < available
                        && (scan.quoted
                            || ![d.delimiter, b'\r', b'\n'].contains(&input[scan.len - base])))
                {
                    return Err(Error::at(bound, self.at + ceiling));
                }
                if scan.len == available && !eof {
                    return Ok(None);
                }
                if scan.quoted {
                    return Err(Error::at(Kind::Quote, self.at + scan.len));
                }
                break;
            }
            if scan.len >= scan.poll {
                if stop() {
                    return Err(Error::at(Kind::Cancelled, self.at + scan.len));
                }
                scan.poll = scan.len.saturating_add(POLL);
            }
            let cut = scan.poll.min(last);
            let rest = &input[scan.len - base..cut - base];
            if scan.quoted {
                if let Some(n) = find_quote(rest, d.quote) {
                    scan.len += n + 1;
                    scan.pending_quote = true;
                    continue;
                }
            } else if let Some(n) = self.find_control(rest) {
                scan.len += n;
                break;
            }
            scan.len = cut;
        }
        self.ending(scan, &input[scan.len - base..], eof)
    }

    #[inline]
    fn ending(&self, scan: &mut Scan, tail: &[u8], eof: bool) -> Result<Option<End>, Error> {
        Ok(match tail {
            [] => Some(End::Eof),
            [b, ..] if *b == self.dialect.delimiter => Some(End::Delimiter),
            [b'\n', ..] => Some(End::Lf),
            [b'\r', b'\n', ..] => Some(End::CrLf),
            [b'\r'] if !eof => {
                scan.pending_cr = true;
                None
            }
            [b'\r', ..] => Some(End::Cr),
            _ => return Err(Error::at(Kind::Quote, self.at + scan.len)),
        })
    }
}

/// Proper prefixes of the initial UTF-8 mark. The discriminant is the
/// number of bytes to replay from MARK if the next byte differs.
#[derive(Debug)]
enum MarkPrefix {
    Empty = 0,
    Ef = 1,
    EfBb = 2,
}

/// Position within a chunked input, shared by the two chunk readers.
#[derive(Debug)]
pub(crate) struct Chunks {
    pub(crate) records: Records,
    scan: Scan,
    mark: Option<MarkPrefix>,
}

impl Chunks {
    pub(crate) fn new(dialect: Dialect, limits: Limits, width: Width) -> Result<Self, Error> {
        Ok(Self {
            records: Records::new(dialect, limits, width)?,
            scan: Scan::default(),
            mark: (dialect.mark != Mark::Keep).then_some(MarkPrefix::Empty),
        })
    }

    /// Scan a chunk. Pass each newly read run of a field to `part`, with the
    /// progress before the run and the end of the field if known. At an end,
    /// `part` calls [`Records::complete`].
    pub(crate) fn accept<E: From<Error>>(
        &mut self,
        mut input: &[u8],
        eof: bool,
        stop: &mut impl FnMut() -> bool,
        part: &mut impl FnMut(&mut Records, &Scan, &[u8], Option<End>) -> Result<(), E>,
    ) -> Result<(), E> {
        // Keep a possible leading mark separately. On a mismatch the prefix
        // belongs to the first field and has no ASCII control byte.
        if let Some(prefix) = self.mark.take() {
            let n = prefix as usize;
            let remaining = &MARK[n..];
            if input.starts_with(remaining) {
                self.records.mark()?;
                input = &input[remaining.len()..];
            } else if !eof && remaining.starts_with(input) {
                // Empty feeds never reach this point. Only EF or EF BB can remain.
                self.mark = Some(if n + input.len() == 1 {
                    MarkPrefix::Ef
                } else {
                    MarkPrefix::EfBb
                });
                return Ok(());
            } else if n > 0 {
                self.consume(&MARK[..n], false, stop, part)?;
            }
        }
        self.consume(input, eof, stop, part)
    }

    fn consume<E: From<Error>>(
        &mut self,
        mut input: &[u8],
        eof: bool,
        stop: &mut impl FnMut() -> bool,
        part: &mut impl FnMut(&mut Records, &Scan, &[u8], Option<End>) -> Result<(), E>,
    ) -> Result<(), E> {
        let mut offset = self.records.at + self.scan.len + usize::from(self.scan.pending_cr);
        if offset.checked_add(input.len()).is_none() {
            return Err(Error::at(Kind::InputBytes, usize::MAX).into());
        }
        while !input.is_empty()
            || (eof && (self.scan.len > 0 || self.scan.pending_cr || self.records.count > 0))
        {
            let saved = self.scan.len;
            let end = self.records.scan(&mut self.scan, input, eof, stop)?;
            let run = &input[..self.scan.len - saved];
            part(&mut self.records, &self.scan, run, end)?;
            if end.is_none() {
                break;
            }
            self.scan = Scan::default();
            input = &input[self.records.at - offset..];
            offset = self.records.at;
        }
        Ok(())
    }
}

/// Read an input in arbitrary chunks. A field borrows the chunk if its
/// spelling and ending are complete there. Otherwise the reader keeps the
/// spelling in caller storage until the next chunk or the end of input.
/// The callback may use the field only for the duration of the call.
/// Treat all fields as provisional until [`Self::finish`] succeeds.
#[derive(Debug)]
pub struct StreamReader<'a> {
    chunks: Chunks,
    scratch: &'a mut [u8],
    failure: Option<Error>,
}

impl<'a> StreamReader<'a> {
    /// Open a stream with space to join fields. To accept every split,
    /// provide room for the largest raw field, including quotes, without
    /// its delimiter or record ending. Decoding doubled quotes uses separate
    /// space passed to [`Field::decode`].
    ///
    /// # Errors
    /// [`Kind::Dialect`] for invalid controls.
    pub fn new(
        dialect: Dialect,
        limits: Limits,
        width: Width,
        scratch: &'a mut [u8],
    ) -> Result<Self, Error> {
        Ok(Self {
            chunks: Chunks::new(dialect, limits, width)?,
            scratch,
            failure: None,
        })
    }

    /// Accept a chunk and visit each completed field. Empty chunks do nothing.
    ///
    /// # Errors
    /// The refusals of [`Reader::new`] and [`Reader::next_field`], with
    /// absolute input offsets. [`Kind::Space`] reports the first byte that
    /// did not fit and the capacity needed so far. [`Kind::InputBytes`]
    /// refuses a chunk that would overflow the stream position. The first
    /// error persists for all later calls.
    pub fn feed(&mut self, input: &[u8], visit: impl FnMut(Field<'_>)) -> Result<(), Error> {
        self.feed_with(input, visit, || false)
    }

    /// As [`Self::feed`], polling before each field and during long scans.
    ///
    /// # Errors
    /// Those of [`Self::feed`] and [`Kind::Cancelled`] if `stop` returns true.
    pub fn feed_with(
        &mut self,
        input: &[u8],
        mut visit: impl FnMut(Field<'_>),
        mut stop: impl FnMut() -> bool,
    ) -> Result<(), Error> {
        if let Some(error) = self.failure {
            return Err(error);
        }
        if input.is_empty() {
            return Ok(());
        }
        let result = self.accept(input, false, &mut visit, &mut stop);
        self.failure = result.err();
        result
    }

    /// End the input, visit any remaining field and return the final counts.
    ///
    /// # Errors
    /// Those of [`Self::feed`], including an unclosed quote or incomplete UTF-8.
    pub fn finish(self, visit: impl FnMut(Field<'_>)) -> Result<Summary, Error> {
        self.finish_with(visit, || false)
    }

    /// As [`Self::finish`], polling before a final empty field.
    ///
    /// # Errors
    /// Those of [`Self::feed_with`].
    pub fn finish_with(
        mut self,
        mut visit: impl FnMut(Field<'_>),
        mut stop: impl FnMut() -> bool,
    ) -> Result<Summary, Error> {
        if let Some(error) = self.failure {
            return Err(error);
        }
        self.accept(&[], true, &mut visit, &mut stop)?;
        Ok(self.chunks.records.summary)
    }

    fn accept(
        &mut self,
        input: &[u8],
        eof: bool,
        visit: &mut impl FnMut(Field<'_>),
        stop: &mut impl FnMut() -> bool,
    ) -> Result<(), Error> {
        let scratch = &mut *self.scratch;
        self.chunks
            .accept(input, eof, stop, &mut |records, scan, run, end| {
                let needed = scan.len;
                let saved = needed - run.len();
                let raw = if saved == 0 && end.is_some() {
                    run
                } else {
                    let space = scratch.len();
                    let dst = scratch
                        .get_mut(..needed)
                        .ok_or_else(|| Error::at(Kind::Space { needed }, records.at + space))?;
                    dst[saved..].copy_from_slice(run);
                    dst
                };
                if let Some(end) = end {
                    visit(records.field(raw, scan, end)?);
                }
                Ok(())
            })
    }
}
