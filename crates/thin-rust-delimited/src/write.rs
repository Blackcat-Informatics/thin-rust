// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Render one checked field at a time into caller storage.

use crate::{Dialect, End, Error, Kind, MARK, Mark};

/// How to spell a present value.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Quote {
    /// Quote only where needed for an unambiguous read.
    Minimal,
    /// Require a bare field.
    Bare,
    /// Always enclose the field and double embedded quotes.
    Always,
}

/// Writes successive fields, including their following delimiter or ending.
/// A caller chooses each field's spelling and each record's ending.
#[derive(Debug)]
pub struct Writer {
    dialect: Dialect,
    previous: Option<End>,
}

impl Writer {
    /// Begin a stream with no leading mark.
    ///
    /// # Errors
    /// Return [`Kind::Dialect`] for invalid controls.
    #[inline]
    pub fn new(dialect: Dialect) -> Result<Self, Error> {
        dialect.check()?;
        Ok(Self {
            dialect,
            previous: None,
        })
    }

    /// Write one field and its following separator to the beginning of
    /// `out`. Return the number of bytes written. Null requires a declared
    /// bare spelling. Use [`End::Eof`] only for the last field.
    ///
    /// # Errors
    /// Refuse an inadmissible ending, an ambiguous spelling, a field after
    /// [`End::Eof`], a length overflow or insufficient space. Both the writer
    /// and the buffer stay unchanged on refusal.
    #[inline]
    pub fn write(
        &mut self,
        value: Option<&str>,
        quote: Quote,
        end: End,
        out: &mut [u8],
    ) -> Result<usize, Error> {
        self.write_with(value, quote, end, out, || false)
    }

    /// As [`Self::write`], checking for cancellation before and during sizing.
    ///
    /// # Errors
    /// The errors of [`Self::write`] and [`Kind::Cancelled`] if `stop` returns true.
    #[inline]
    pub fn write_with(
        &mut self,
        value: Option<&str>,
        quote: Quote,
        end: End,
        out: &mut [u8],
        stop: impl FnMut() -> bool,
    ) -> Result<usize, Error> {
        self.prepare(value, quote, end, stop)?.write(out)
    }

    /// Determine the complete byte cost once, before reserving caller storage.
    /// Poll `stop` before and during sizing. Dropping the result leaves the
    /// stream at the same field.
    ///
    /// # Errors
    /// Refuse invalid spelling, ending, length overflow or a finished stream
    /// as in [`Self::write`]. Return [`Kind::Cancelled`] when `stop` requests it.
    #[inline]
    pub fn prepare<'a>(
        &'a mut self,
        value: Option<&'a str>,
        quote: Quote,
        end: End,
        mut stop: impl FnMut() -> bool,
    ) -> Result<Prepared<'a>, Error> {
        if stop() {
            return Err(Error::at(Kind::Cancelled, 0));
        }
        let d = &self.dialect;
        if self.previous == Some(End::Eof) {
            return Err(Error::at(Kind::Finished, 0));
        }
        if !d.endings.allows(end) {
            return Err(Error::at(Kind::Ending, 0));
        }
        let invalid = Error::at(Kind::Spelling, 0);
        let text = match value {
            Some(s) => s.as_bytes(),
            None if quote != Quote::Always => d.null.spelling().ok_or(invalid)?,
            None => return Err(invalid),
        };
        // A lone empty field at EOF disappears. LF immediately after CR
        // would combine with that CR and erase a record.
        let ambiguous = text.is_empty()
            && ((end == End::Eof && self.previous != Some(End::Delimiter))
                || (end == End::Lf && self.previous == Some(End::Cr)));
        let mut required = ambiguous
            || (value.is_some()
                && (d.null.matches(text)
                    || (self.previous.is_none()
                        && d.mark != Mark::Keep
                        && text.starts_with(MARK))));
        let mut doubles = 0;
        let mut rest = text;
        while !rest.is_empty() {
            if rest.len() != text.len() && stop() {
                return Err(Error::at(Kind::Cancelled, 0));
            }
            let (chunk, tail) = rest.split_at(rest.len().min(32 * 1024));
            rest = tail;
            for &b in chunk {
                if b == d.quote {
                    required = true;
                    doubles += 1;
                } else if b == d.delimiter || matches!(b, b'\r' | b'\n') {
                    required = true;
                }
            }
        }
        if required && (quote == Quote::Bare || value.is_none()) {
            return Err(invalid);
        }
        let quoted = required || quote == Quote::Always;
        let suffix = d.suffix(end);
        let extra = if quoted { 2 + doubles } else { 0 };
        let needed = text
            .len()
            .checked_add(extra + suffix.len())
            .ok_or(Error::at(Kind::FieldBytes, 0))?;
        Ok(Prepared {
            previous: &mut self.previous,
            text,
            d,
            end,
            needed,
            doubled: doubles != 0,
            quoted,
        })
    }
}

/// A checked spelling and its ending, ready to write to caller storage.
#[derive(Debug)]
pub struct Prepared<'a> {
    previous: &'a mut Option<End>,
    text: &'a [u8],
    d: &'a Dialect,
    end: End,
    needed: usize,
    quoted: bool,
    doubled: bool,
}

impl Prepared<'_> {
    /// Number of destination bytes needed, including the separator.
    #[must_use]
    pub const fn needed(&self) -> usize {
        self.needed
    }

    /// Write the prepared field and advance the stream by one field.
    ///
    /// # Errors
    /// [`Kind::Space`] leaves the destination and the writer unchanged.
    #[inline]
    pub fn write(self, out: &mut [u8]) -> Result<usize, Error> {
        let needed = self.needed;
        let size = out.len();
        let dst = out
            .get_mut(..needed)
            .ok_or(Error::at(Kind::Space { needed }, size))?;
        let mut start = 0;
        self.emit(|part| {
            let end = start + part.len();
            dst[start..end].copy_from_slice(part);
            start = end;
        });
        Ok(needed)
    }

    /// Send the checked spelling and separator to an infallible sink in
    /// order. The sink must take every byte. Reserve [`Self::needed`] bytes
    /// before this call if the destination can grow.
    #[inline]
    pub fn emit(self, mut sink: impl FnMut(&[u8])) {
        let Ok(()) = self.try_emit(|bytes| {
            sink(bytes);
            Ok::<_, core::convert::Infallible>(())
        });
    }

    /// Send the spelling and separator in order. The sink accepts a whole
    /// piece with `Ok(())`. A piece may be empty.
    ///
    /// # Errors
    /// Return the first sink error without advancing the writer. The sink
    /// keeps any bytes already accepted. Roll them back or discard the
    /// destination before preparing and emitting the field again.
    #[inline]
    pub fn try_emit<E>(self, mut sink: impl FnMut(&[u8]) -> Result<(), E>) -> Result<(), E> {
        let Self {
            previous,
            mut text,
            d,
            end,
            quoted,
            doubled,
            ..
        } = self;
        if quoted {
            let quote = core::slice::from_ref(&d.quote);
            sink(quote)?;
            if doubled {
                while let Some(i) = text.iter().position(|&b| b == d.quote) {
                    let (part, rest) = text.split_at(i + 1);
                    sink(part)?;
                    sink(quote)?;
                    text = rest;
                }
            }
            sink(text)?;
            sink(quote)?;
        } else {
            sink(text)?;
        }
        sink(d.suffix(end))?;
        *previous = Some(end);
        Ok(())
    }
}
