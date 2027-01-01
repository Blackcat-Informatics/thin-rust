// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The limits of one read, and the account of what it has used.

use alloc::vec::Vec;
use core::fmt;

use thin_rust_allocation::{Ceiling, Memory, StorageError};

use crate::error::ParquetError;

/// The deepest nesting that is read or written, whatever [`Limits::depth`] and
/// [`WriteLimits::depth`](crate::WriteLimits::depth) allow. The crate recurses once for each
/// level.
pub const MAX_DEPTH: usize = 64;

/// The limits of one read. The caller states each one, and there are no defaults.
///
/// The totals count everything that one [`ParquetFile`](crate::ParquetFile) reads. A read
/// that would go beyond a limit is refused with [`ParquetError::Limit`] before the step is
/// made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// The bytes of the file.
    pub input_bytes: usize,
    /// The bytes that are decoded out of the file: the Arrow schema and the bodies of the
    /// pages.
    pub decoded_bytes: u64,
    /// The bytes that the reader reserves.
    pub memory_bytes: usize,
    /// The levels of nested fields. A field of the schema itself is at level 1.
    /// [`MAX_DEPTH`] applies as well.
    pub depth: usize,
    /// The elements of the schema at every level, without its root.
    pub fields: usize,
    /// The rows of all row groups.
    pub rows: u64,
    /// The slots of all columns, with one for each null and each empty list.
    pub cells: u64,
    /// The bytes of names, metadata and UTF-8 columns.
    pub text_bytes: u64,
    /// The steps of the reader: one for each field of a metadata structure, each element of a
    /// list in it, each slot and each byte of a UTF-8 column. Opening a column takes one for
    /// each field on the path to it, and decoding the Arrow schema takes one for each byte
    /// of its Base64 text. The schema, the row groups and the metadata of a footer are
    /// passed over once and then read, and so count twice.
    pub work: u64,
}

/// The limit that a read would exceed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum LimitKind {
    /// [`Limits::input_bytes`].
    Input,
    /// [`WriteLimits::output_bytes`](crate::WriteLimits::output_bytes), or what the format
    /// holds where that is lower.
    Output,
    /// [`Limits::decoded_bytes`].
    Decoded,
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
            Self::Output => "output",
            Self::Decoded => "decoded",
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

/// A total that a limit bounds.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Total {
    Decoded,
    Fields,
    Rows,
    Cells,
    Text,
    Work,
}

/// What one read has used of its limits.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Meter {
    pub(crate) limits: Limits,
    /// The bytes that the reader holds.
    held: usize,
    decoded: u64,
    fields: u64,
    rows: u64,
    cells: u64,
    text: u64,
    work: u64,
}

impl Meter {
    pub(crate) const fn new(limits: Limits) -> Self {
        Self {
            limits,
            held: 0,
            decoded: 0,
            fields: 0,
            rows: 0,
            cells: 0,
            text: 0,
            work: 0,
        }
    }

    pub(crate) const fn depth(&self, depth: usize, offset: usize) -> Result<(), ParquetError> {
        let limit = if self.limits.depth < MAX_DEPTH {
            self.limits.depth
        } else {
            MAX_DEPTH
        };
        if depth > limit {
            return Err(ParquetError::Limit {
                kind: LimitKind::Depth,
                limit: wide(limit),
                offset,
            });
        }
        Ok(())
    }

    /// Adds `amount` to one total, and refuses a total beyond its limit.
    #[inline]
    pub(crate) fn charge(
        &mut self,
        total: Total,
        amount: u64,
        offset: usize,
    ) -> Result<(), ParquetError> {
        let limits = &self.limits;
        let (used, limit, kind) = match total {
            Total::Decoded => (&mut self.decoded, limits.decoded_bytes, LimitKind::Decoded),
            Total::Fields => (&mut self.fields, wide(limits.fields), LimitKind::Fields),
            Total::Rows => (&mut self.rows, limits.rows, LimitKind::Rows),
            Total::Cells => (&mut self.cells, limits.cells, LimitKind::Cells),
            Total::Text => (&mut self.text, limits.text_bytes, LimitKind::Text),
            Total::Work => (&mut self.work, limits.work, LimitKind::Work),
        };
        *used = used
            .checked_add(amount)
            .filter(|&next| next <= limit)
            .ok_or(ParquetError::Limit {
                kind,
                limit,
                offset,
            })?;
        Ok(())
    }

    /// Reserves `count` elements in an empty vector, within the limit of the memory.
    pub(crate) fn reserve<T>(
        &mut self,
        values: &mut Vec<T>,
        count: usize,
        offset: usize,
    ) -> Result<(), ParquetError> {
        let limit = self.limits.memory_bytes;
        let refusal = ParquetError::Limit {
            kind: LimitKind::Memory,
            limit: wide(limit),
            offset,
        };
        Memory::resume(&mut Ceiling(limit), self.held)
            .reserve(values, count)
            .map_err(|error| match error {
                StorageError::AdmissionFailed => refusal,
                error => ParquetError::Storage { error },
            })?;
        let bytes = values.capacity().checked_mul(size_of::<T>());
        self.held = bytes
            .and_then(|bytes| self.held.checked_add(bytes))
            .ok_or(refusal)?;
        Ok(())
    }

    /// Gives back the bytes of a vector that the reader drops.
    pub(crate) fn release<T>(&mut self, values: &Vec<T>) {
        let bytes = values.capacity().saturating_mul(size_of::<T>());
        self.held = self.held.saturating_sub(bytes);
    }
}

/// A `usize` has at most 64 bits on every target of the Rust toolchain.
pub(crate) const fn wide(value: usize) -> u64 {
    value as u64
}
