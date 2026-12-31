// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Checked reading of the `FlatBuffers` layout: tables, vectors and strings.
//!
//! Every offset is checked where it is followed. Offsets to tables, vectors and strings
//! are unsigned and not zero, so they lead forward and no path through them is a cycle.

use crate::error::ArrowError;

/// One serialized buffer, and its position in the input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Buffer<'a> {
    bytes: &'a [u8],
    base: usize,
}

impl<'a> Buffer<'a> {
    pub(crate) const fn new(bytes: &'a [u8], base: usize) -> Self {
        Self { bytes, base }
    }

    /// The table to which the offset at the start of the buffer leads.
    pub(crate) fn root(self) -> Result<Table<'a>, ArrowError> {
        Table::at(self, self.follow(0)?)
    }

    fn malformed(self, at: usize) -> ArrowError {
        ArrowError::MalformedMetadata {
            offset: self.base.saturating_add(at),
        }
    }

    fn array<const N: usize>(self, at: usize) -> Result<[u8; N], ArrowError> {
        self.bytes
            .get(at..)
            .and_then(|rest| rest.first_chunk())
            .copied()
            .ok_or_else(|| self.malformed(at))
    }

    /// The position to which the offset at `at` leads.
    fn follow(self, at: usize) -> Result<usize, ArrowError> {
        let offset = u32::from_le_bytes(self.array(at)?);
        usize::try_from(offset)
            .ok()
            .filter(|&offset| offset != 0)
            .and_then(|offset| at.checked_add(offset))
            .filter(|&target| target < self.bytes.len())
            .ok_or_else(|| self.malformed(at))
    }

    /// The vector at `at`, whose elements have `width` bytes each.
    fn vector(self, at: usize, width: usize) -> Result<Vector<'a>, ArrowError> {
        let count = u32::from_le_bytes(self.array(at)?);
        // The four bytes of the count were read, so the sum is inside the buffer.
        let start = at + 4;
        usize::try_from(count)
            .ok()
            .and_then(|count| count.checked_mul(width))
            .and_then(|length| start.checked_add(length))
            .and_then(|end| self.bytes.get(start..end))
            .map(|bytes| Vector {
                buffer: self,
                start,
                width,
                bytes,
            })
            .ok_or_else(|| self.malformed(at))
    }
}

/// One table: its fields by slot, in the order in which the schema declares them.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Table<'a> {
    buffer: Buffer<'a>,
    position: usize,
    size: usize,
    slots: &'a [u8],
}

impl<'a> Table<'a> {
    fn at(buffer: Buffer<'a>, position: usize) -> Result<Self, ArrowError> {
        let back = i64::from(i32::from_le_bytes(buffer.array(position)?));
        let vtable = i64::try_from(position)
            .ok()
            .and_then(|position| position.checked_sub(back))
            .and_then(|vtable| usize::try_from(vtable).ok())
            .ok_or_else(|| buffer.malformed(position))?;
        let length = usize::from(u16::from_le_bytes(buffer.array(vtable)?));
        let slots = vtable
            .checked_add(length)
            .filter(|_| length.is_multiple_of(2))
            .and_then(|end| buffer.bytes.get(vtable..end))
            .and_then(|table| table.get(4..))
            .ok_or_else(|| buffer.malformed(vtable))?;
        // The length covers four bytes, so the size is inside the buffer as well.
        let size = usize::from(u16::from_le_bytes(buffer.array(vtable + 2)?));
        if size < 4 || buffer.bytes.len() - position < size {
            return Err(buffer.malformed(vtable + 2));
        }
        Ok(Self {
            buffer,
            position,
            size,
            slots,
        })
    }

    /// The position of the table in the input.
    pub(crate) const fn offset(&self) -> usize {
        self.buffer.base.saturating_add(self.position)
    }

    /// The position of a field with `width` bytes, or none where it is absent.
    fn field(&self, slot: usize, width: usize) -> Result<Option<usize>, ArrowError> {
        let (entries, _) = self.slots.as_chunks::<2>();
        let Some(&entry) = entries.get(slot) else {
            return Ok(None);
        };
        let entry = usize::from(u16::from_le_bytes(entry));
        if entry == 0 {
            return Ok(None);
        }
        if entry < 4 || entry + width > self.size {
            return Err(self.buffer.malformed(self.position));
        }
        Ok(Some(self.position + entry))
    }

    fn scalar<const N: usize>(&self, slot: usize) -> Result<Option<[u8; N]>, ArrowError> {
        self.field(slot, N)?
            .map(|at| self.buffer.array(at))
            .transpose()
    }

    pub(crate) fn u8(&self, slot: usize) -> Result<u8, ArrowError> {
        Ok(self.scalar(slot)?.map_or(0, u8::from_le_bytes))
    }

    pub(crate) fn bool(&self, slot: usize) -> Result<bool, ArrowError> {
        Ok(self.u8(slot)? != 0)
    }

    pub(crate) fn i16(&self, slot: usize, default: i16) -> Result<i16, ArrowError> {
        Ok(self.scalar(slot)?.map_or(default, i16::from_le_bytes))
    }

    pub(crate) fn i32(&self, slot: usize, default: i32) -> Result<i32, ArrowError> {
        Ok(self.scalar(slot)?.map_or(default, i32::from_le_bytes))
    }

    pub(crate) fn i64(&self, slot: usize) -> Result<i64, ArrowError> {
        Ok(self.scalar(slot)?.map_or(0, i64::from_le_bytes))
    }

    pub(crate) fn table(&self, slot: usize) -> Result<Option<Table<'a>>, ArrowError> {
        self.field(slot, 4)?
            .map(|at| Table::at(self.buffer, self.buffer.follow(at)?))
            .transpose()
    }

    /// The vector in `slot`, whose elements have `width` bytes. An absent vector is
    /// empty.
    pub(crate) fn vector(&self, slot: usize, width: usize) -> Result<Vector<'a>, ArrowError> {
        match self.field(slot, 4)? {
            Some(at) => self.buffer.vector(self.buffer.follow(at)?, width),
            None => Ok(Vector {
                buffer: self.buffer,
                start: 0,
                width,
                bytes: &[],
            }),
        }
    }

    /// The bytes of the string in `slot`, without the zero byte that ends it.
    pub(crate) fn string(&self, slot: usize) -> Result<Option<&'a [u8]>, ArrowError> {
        let Some(at) = self.field(slot, 4)? else {
            return Ok(None);
        };
        let text = self.buffer.vector(self.buffer.follow(at)?, 1)?;
        let end = text.start + text.bytes.len();
        if self.buffer.bytes.get(end) != Some(&0) {
            return Err(self.buffer.malformed(end));
        }
        Ok(Some(text.bytes))
    }

    /// The string in `slot` as UTF-8 text.
    pub(crate) fn text(&self, slot: usize) -> Result<Option<&'a str>, ArrowError> {
        self.string(slot)?
            .map(|bytes| {
                core::str::from_utf8(bytes).map_err(|_| ArrowError::InvalidText {
                    offset: self.offset(),
                })
            })
            .transpose()
    }
}

/// A vector of elements that all have the same width.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Vector<'a> {
    buffer: Buffer<'a>,
    start: usize,
    width: usize,
    bytes: &'a [u8],
}

impl<'a> Vector<'a> {
    pub(crate) const fn len(&self) -> usize {
        self.bytes.len() / self.width
    }

    pub(crate) const fn bytes(&self) -> &'a [u8] {
        self.bytes
    }

    /// The position of the first element in the input.
    pub(crate) const fn offset(&self) -> usize {
        self.buffer.base.saturating_add(self.start)
    }

    /// The table to which element `index` of a vector of offsets leads.
    pub(crate) fn table(&self, index: usize) -> Result<Table<'a>, ArrowError> {
        let at = index
            .checked_mul(self.width)
            .filter(|&at| at < self.bytes.len())
            .ok_or_else(|| self.buffer.malformed(self.start))?;
        Table::at(self.buffer, self.buffer.follow(self.start + at)?)
    }
}
