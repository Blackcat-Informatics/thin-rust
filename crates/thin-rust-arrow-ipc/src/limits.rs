// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The limits of one read or write, and the account of what it has used.

use core::fmt;

use crate::error::ArrowError;

/// The deepest nesting that a reader follows, whatever [`Limits::depth`] allows. The
/// reader recurses once for each level.
pub const MAX_DEPTH: usize = 64;

/// The limits of one read. The caller states each one, and there are no defaults.
///
/// The totals count the whole stream, from its schema to its last batch. A read that
/// would go beyond a limit is refused with [`ArrowError::Limit`] before the step is made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// The bytes of the input.
    pub input_bytes: usize,
    /// The bytes of all buffers of all batches, as their descriptions state them.
    pub decoded_bytes: u64,
    /// The bytes that the reader reserves. It makes two reservations when it reads the
    /// schema, each with one record for every field, and none after that. The records
    /// are smaller on a 32-bit target.
    pub memory_bytes: usize,
    /// The levels of nested fields. A field of the schema itself is at level 1.
    /// [`MAX_DEPTH`] applies as well.
    pub depth: usize,
    /// The fields of the schema at every level.
    pub fields: usize,
    /// The rows of all batches.
    pub rows: u64,
    /// The slots of all arrays at every level.
    pub cells: u64,
    /// The bytes of names, time zones, metadata and UTF-8 columns.
    pub text_bytes: u64,
    /// The steps of the reader: one for each field, metadata entry, array description
    /// and buffer description, for each slot and for each byte of a UTF-8 column.
    pub work: u64,
}

/// The limits of one written stream. The caller states each one, and there are no
/// defaults.
///
/// The totals count the whole stream, from its schema to its end. A step beyond a limit is
/// refused with [`ArrowError::Limit`] before it is made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WriteLimits {
    /// The bytes of the stream. The vector of the caller grows by a quarter of its
    /// capacity at a time, or by more where one step needs it, and never by more than this
    /// limit still allows.
    pub output_bytes: u64,
    /// The bytes that the writer reserves beside the output. It makes one reservation,
    /// with one record for every field.
    pub memory_bytes: usize,
    /// The levels of nested fields, as in [`Limits::depth`].
    pub depth: usize,
    /// The fields of the schema at every level.
    pub fields: usize,
    /// The rows of all batches. The total cannot pass `i64::MAX`, the most that the format
    /// holds for one batch.
    pub rows: u64,
    /// The slots of all arrays at every level. The total cannot pass `i64::MAX`, the most
    /// that the format holds for one array.
    pub cells: u64,
    /// The bytes of names, time zones, metadata and UTF-8 columns.
    pub text_bytes: u64,
    /// The steps of the writer: one for each field, metadata entry, array and buffer, for
    /// each slot and for each byte of a UTF-8 column.
    pub work: u64,
}

/// The limit that a read or a write would exceed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum LimitKind {
    /// [`Limits::input_bytes`].
    Input,
    /// [`Limits::decoded_bytes`].
    Decoded,
    /// [`WriteLimits::output_bytes`], or the 31 bits of a size in the metadata.
    Output,
    /// [`Limits::memory_bytes`].
    Memory,
    /// [`Limits::depth`], or [`MAX_DEPTH`] where that is lower.
    Depth,
    /// [`Limits::fields`].
    Fields,
    /// [`Limits::rows`].
    Rows,
    /// [`Limits::cells`].
    Cells,
    /// [`Limits::text_bytes`].
    Text,
    /// [`Limits::work`].
    Work,
}

impl LimitKind {
    /// The stable name of the limit, which structured inspection reports.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Input => "input",
            Self::Decoded => "decoded",
            Self::Output => "output",
            Self::Memory => "memory",
            Self::Depth => "depth",
            Self::Fields => "fields",
            Self::Rows => "rows",
            Self::Cells => "cells",
            Self::Text => "text",
            Self::Work => "work",
        }
    }
}

impl fmt::Display for LimitKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// What one read or write has used of its limits.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Meter {
    pub(crate) limits: Limits,
    fields: u64,
    /// The bytes of the buffers that were read, or of the stream that was written.
    bytes: u64,
    rows: u64,
    cells: u64,
    text: u64,
    work: u64,
}

impl Meter {
    pub(crate) const fn new(limits: Limits) -> Self {
        Self {
            limits,
            fields: 0,
            bytes: 0,
            rows: 0,
            cells: 0,
            text: 0,
            work: 0,
        }
    }

    /// The account of a write, where `decoded_bytes` holds the limit of the output. The
    /// format holds the rows of a batch and the slots of an array in 63 bits, and a total
    /// within them keeps each one within them.
    pub(crate) const fn for_writer(limits: WriteLimits) -> Self {
        Self::new(Limits {
            input_bytes: 0,
            decoded_bytes: limits.output_bytes,
            memory_bytes: limits.memory_bytes,
            depth: limits.depth,
            fields: limits.fields,
            rows: at_most_63_bits(limits.rows),
            cells: at_most_63_bits(limits.cells),
            text_bytes: limits.text_bytes,
            work: limits.work,
        })
    }

    pub(crate) fn field(&mut self, offset: usize) -> Result<(), ArrowError> {
        let limit = wide(self.limits.fields);
        add(&mut self.fields, 1, limit, LimitKind::Fields, offset)?;
        self.work(1, offset)
    }

    pub(crate) const fn depth(&self, depth: usize, offset: usize) -> Result<(), ArrowError> {
        let limit = if self.limits.depth < MAX_DEPTH {
            self.limits.depth
        } else {
            MAX_DEPTH
        };
        if depth > limit {
            return Err(ArrowError::Limit {
                kind: LimitKind::Depth,
                limit: wide(limit),
                offset,
            });
        }
        Ok(())
    }

    pub(crate) fn decoded(&mut self, bytes: usize, offset: usize) -> Result<(), ArrowError> {
        let limit = self.limits.decoded_bytes;
        let kind = LimitKind::Decoded;
        add(&mut self.bytes, wide(bytes), limit, kind, offset)
    }

    /// Admits bytes of the stream that is written, and gives how many more may follow.
    pub(crate) fn output(&mut self, bytes: usize, offset: usize) -> Result<u64, ArrowError> {
        let limit = self.limits.decoded_bytes;
        let kind = LimitKind::Output;
        add(&mut self.bytes, wide(bytes), limit, kind, offset)?;
        Ok(limit - self.bytes)
    }

    pub(crate) fn rows(&mut self, rows: usize, offset: usize) -> Result<(), ArrowError> {
        let limit = self.limits.rows;
        add(&mut self.rows, wide(rows), limit, LimitKind::Rows, offset)
    }

    pub(crate) fn cells(&mut self, cells: usize, offset: usize) -> Result<(), ArrowError> {
        let limit = self.limits.cells;
        let kind = LimitKind::Cells;
        add(&mut self.cells, wide(cells), limit, kind, offset)?;
        self.work(cells, offset)
    }

    pub(crate) fn text(&mut self, bytes: usize, offset: usize) -> Result<(), ArrowError> {
        let limit = self.limits.text_bytes;
        add(&mut self.text, wide(bytes), limit, LimitKind::Text, offset)
    }

    pub(crate) fn work(&mut self, steps: usize, offset: usize) -> Result<(), ArrowError> {
        let limit = self.limits.work;
        add(&mut self.work, wide(steps), limit, LimitKind::Work, offset)
    }
}

const fn at_most_63_bits(limit: u64) -> u64 {
    if limit > i64::MAX.cast_unsigned() {
        return i64::MAX.cast_unsigned();
    }
    limit
}

/// A `usize` has at most 64 bits on every target of the Rust toolchain.
pub(crate) const fn wide(value: usize) -> u64 {
    value as u64
}

fn add(
    total: &mut u64,
    amount: u64,
    limit: u64,
    kind: LimitKind,
    offset: usize,
) -> Result<(), ArrowError> {
    *total = total
        .checked_add(amount)
        .filter(|&next| next <= limit)
        .ok_or(ArrowError::Limit {
            kind,
            limit,
            offset,
        })?;
    Ok(())
}
