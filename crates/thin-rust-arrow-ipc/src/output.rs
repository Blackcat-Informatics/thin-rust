// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Bounded writing of one message, and of the `FlatBuffers` layout in its metadata.
//!
//! Every position counts from the start of the message. The metadata starts at 8, so a
//! position has the same alignment in the message as in the metadata. A table is written
//! before the parts that it refers to, and each reference is filled in when its target is
//! written.

use alloc::vec::Vec;

use thin_rust_allocation::{StorageError, bounded_growth_capacity};

use crate::error::ArrowError;
use crate::limits::{LimitKind, Meter};

/// The end of the caller's vector, where one message is written.
pub(crate) struct Output<'o> {
    bytes: &'o mut Vec<u8>,
    /// The length of the vector before the message.
    start: usize,
    /// The bytes of the stream before the message.
    before: usize,
    pub(crate) meter: &'o mut Meter,
}

impl<'o> Output<'o> {
    pub(crate) const fn new(bytes: &'o mut Vec<u8>, before: usize, meter: &'o mut Meter) -> Self {
        Self {
            start: bytes.len(),
            bytes,
            before,
            meter,
        }
    }

    /// The bytes of the message so far.
    pub(crate) const fn position(&self) -> usize {
        self.bytes.len() - self.start
    }

    /// The bytes of the stream so far.
    pub(crate) const fn offset(&self) -> usize {
        self.before.saturating_add(self.position())
    }

    /// Admits `count` more bytes, and then reserves them.
    pub(crate) fn reserve(&mut self, count: usize) -> Result<(), ArrowError> {
        let left = self.meter.output(count, self.offset())?;
        let failed = |error| ArrowError::Storage { error };
        let required = self
            .bytes
            .len()
            .checked_add(count)
            .ok_or(failed(StorageError::SizeOverflow))?;
        if required > self.bytes.capacity() {
            // Spare capacity never passes what the limit still allows.
            let most = required.saturating_add(usize::try_from(left).unwrap_or(usize::MAX));
            let capacity = bounded_growth_capacity::<u8>(self.bytes.capacity(), required)
                .unwrap_or(required)
                .min(most);
            self.bytes
                .try_reserve_exact(capacity - self.bytes.len())
                .map_err(|_| failed(StorageError::AllocationFailed))?;
        }
        Ok(())
    }

    pub(crate) fn append(&mut self, bytes: &[u8]) -> Result<(), ArrowError> {
        self.reserve(bytes.len())?;
        self.bytes.extend_from_slice(bytes);
        Ok(())
    }

    /// Appends zeros and gives their position.
    pub(crate) fn zeros(&mut self, count: usize) -> Result<usize, ArrowError> {
        self.reserve(count)?;
        let at = self.position();
        self.bytes.resize(self.bytes.len() + count, 0);
        Ok(at)
    }

    /// Appends zeros until `ahead` more bytes would end at a multiple of `alignment`.
    pub(crate) fn align(&mut self, alignment: usize, ahead: usize) -> Result<(), ArrowError> {
        let end = self.position() + ahead;
        self.zeros(end.next_multiple_of(alignment) - end)?;
        Ok(())
    }

    /// The bytes from `at`, which were written before.
    pub(crate) fn written(&mut self, at: usize) -> &mut [u8] {
        self.bytes.get_mut(self.start + at..).unwrap_or_default()
    }

    /// Replaces bytes that were written before.
    pub(crate) fn put<const N: usize>(&mut self, at: usize, bytes: [u8; N]) {
        if let Some(written) = self.written(at).first_chunk_mut() {
            *written = bytes;
        }
    }

    /// A size or a distance in the metadata, which the format holds in 31 bits.
    fn size(&self, value: usize) -> Result<[u8; 4], ArrowError> {
        i32::try_from(value)
            .map(i32::to_le_bytes)
            .map_err(|_| ArrowError::Limit {
                kind: LimitKind::Output,
                limit: 0x7fff_ffff,
                offset: self.offset(),
            })
    }

    /// Appends the frame and the offset to the first table, and gives the position of
    /// that offset.
    pub(crate) fn frame(&mut self) -> Result<usize, ArrowError> {
        self.append(&[0xff; 4])?;
        self.zeros(4)?;
        self.zeros(4)
    }

    /// Ends the metadata, and gives the position of the body.
    pub(crate) fn end_metadata(&mut self) -> Result<usize, ArrowError> {
        self.align(8, 0)?;
        let body = self.position();
        let size = self.size(body - 8)?;
        self.put(4, size);
        Ok(body)
    }

    /// Fills in the reference at `at` with the distance to `target`, which is after it.
    fn refer(&mut self, at: usize, target: usize) -> Result<(), ArrowError> {
        let distance = self.size(target - at)?;
        self.put(at, distance);
        Ok(())
    }

    /// Appends a table to which the reference at `from` leads. `widths` has the bytes of
    /// each field by slot, and zero for one that is absent. The result has the position
    /// of each field, whose bytes are zero.
    pub(crate) fn table<const N: usize>(
        &mut self,
        from: usize,
        widths: [u8; N],
    ) -> Result<[usize; N], ArrowError> {
        // The table starts with the distance back to its list of field positions.
        self.align(8, 4 + 2 * N)?;
        let list = self.zeros(4 + 2 * N)?;
        let table = self.position();
        let mut end = 4_u16;
        let mut fields = [table; N];
        for (slot, (field, width)) in fields.iter_mut().zip(widths).enumerate() {
            if width == 0 {
                continue;
            }
            let at = end.next_multiple_of(u16::from(width));
            self.put(list + 4 + 2 * slot, at.to_le_bytes());
            *field = table + usize::from(at);
            end = at + u16::from(width);
        }
        self.zeros(usize::from(end))?;
        let size = self.size(table - list)?;
        self.put(table, size);
        self.put(list, [size[0], size[1]]);
        self.put(list + 2, end.to_le_bytes());
        self.refer(from, table)?;
        Ok(fields)
    }

    /// Appends a vector of zeros to which the reference at `from` leads, and gives the
    /// position of its first element.
    pub(crate) fn vector(
        &mut self,
        from: usize,
        count: usize,
        width: usize,
    ) -> Result<usize, ArrowError> {
        self.align(if width < 8 { 4 } else { 8 }, 4)?;
        let length = self.size(count)?;
        let at = self.position();
        self.append(&length)?;
        self.refer(from, at)?;
        let bytes = count.checked_mul(width).ok_or(ArrowError::Storage {
            error: StorageError::SizeOverflow,
        })?;
        self.zeros(bytes)
    }

    /// Appends a string to which the reference at `from` leads.
    pub(crate) fn string(&mut self, from: usize, bytes: &[u8]) -> Result<(), ArrowError> {
        self.meter.text(bytes.len(), self.offset())?;
        self.align(4, 0)?;
        let length = self.size(bytes.len())?;
        self.refer(from, self.position())?;
        self.append(&length)?;
        self.append(bytes)?;
        self.append(&[0])
    }
}
