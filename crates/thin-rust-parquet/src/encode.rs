// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Bounded output: the buffers of a writer, the compact protocol and the coding of levels.

use alloc::vec::Vec;
use core::mem;

use thin_rust_allocation::{Ceiling, Memory, StorageError, bounded_growth_capacity};

use crate::error::ParquetError;
use crate::limits::{LimitKind, wide};

/// The bytes that a writer holds beside its output. A buffer that grows is counted with its
/// replacement until the values have moved.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Held {
    pub(crate) bytes: usize,
    pub(crate) limit: usize,
}

impl Held {
    /// Reserves room for `more` elements after those of `values`, within the limit of the
    /// memory. The size of a growth does not depend on the limit, so a higher limit admits
    /// all that a lower one does.
    #[inline]
    pub(crate) fn grow<T>(
        &mut self,
        values: &mut Vec<T>,
        more: usize,
        offset: usize,
    ) -> Result<(), ParquetError> {
        if more <= values.capacity() - values.len() {
            return Ok(());
        }
        self.enlarge(values, more, offset)
    }

    #[cold]
    fn enlarge<T>(
        &mut self,
        values: &mut Vec<T>,
        more: usize,
        offset: usize,
    ) -> Result<(), ParquetError> {
        let mut ceiling = Ceiling(self.limit);
        let mut memory = Memory::resume(&mut ceiling, self.bytes);
        let result = values
            .len()
            .checked_add(more)
            .ok_or(StorageError::SizeOverflow)
            .and_then(|required| bounded_growth_capacity::<T>(values.capacity(), required))
            .and_then(|capacity| memory.reserve(values, capacity));
        self.bytes = memory.admitted_bytes();
        result.map_err(|error| match error {
            StorageError::AdmissionFailed => ParquetError::Limit {
                kind: LimitKind::Memory,
                limit: wide(self.limit),
                offset,
            },
            error => ParquetError::Storage { error },
        })
    }

    #[inline]
    pub(crate) fn push<T>(
        &mut self,
        values: &mut Vec<T>,
        value: T,
        offset: usize,
    ) -> Result<(), ParquetError> {
        self.grow(values, 1, offset)?;
        values.push(value);
        Ok(())
    }

    /// Drops a buffer and gives back its bytes.
    pub(crate) fn release<T>(&mut self, values: &mut Vec<T>) {
        let bytes = values.capacity().saturating_mul(size_of::<T>());
        drop(mem::take(values));
        self.bytes = self.bytes.saturating_sub(bytes);
    }
}

/// The end of the caller's vector, where the file is written.
pub(crate) struct Output<'o> {
    bytes: &'o mut Vec<u8>,
    /// The length of the vector before this call.
    start: usize,
    /// The bytes of the file before this call.
    before: u64,
    limit: u64,
}

impl<'o> Output<'o> {
    pub(crate) const fn new(bytes: &'o mut Vec<u8>, before: u64, limit: u64) -> Self {
        Self {
            start: bytes.len(),
            bytes,
            before,
            limit,
        }
    }

    /// The bytes of the file so far.
    pub(crate) const fn position(&self) -> u64 {
        self.before
            .saturating_add(wide(self.bytes.len() - self.start))
    }

    /// The position of the file for a refusal.
    pub(crate) fn offset(&self) -> usize {
        usize::try_from(self.position()).unwrap_or(usize::MAX)
    }

    /// Appends bytes that the limit of the output admits.
    pub(crate) fn append(&mut self, bytes: &[u8]) -> Result<(), ParquetError> {
        let end = self.position().saturating_add(wide(bytes.len()));
        if end > self.limit {
            return Err(ParquetError::Limit {
                kind: LimitKind::Output,
                limit: self.limit,
                offset: self.offset(),
            });
        }
        let storage = |error| ParquetError::Storage { error };
        let required = self
            .bytes
            .len()
            .checked_add(bytes.len())
            .ok_or(storage(StorageError::SizeOverflow))?;
        if required > self.bytes.capacity() {
            // Spare capacity never passes what the limit still allows.
            let spare = usize::try_from(self.limit - end).unwrap_or(usize::MAX);
            let capacity = bounded_growth_capacity::<u8>(self.bytes.capacity(), required)
                .unwrap_or(required)
                .min(required.saturating_add(spare));
            self.bytes
                .try_reserve_exact(capacity - self.bytes.len())
                .map_err(|_| storage(StorageError::AllocationFailed))?;
        }
        self.bytes.extend_from_slice(bytes);
        Ok(())
    }
}

/// The types of the compact protocol that the writer uses.
const TRUE: u8 = 1;
const FALSE: u8 = 2;
const BYTE: u8 = 3;
const I32: u8 = 5;
const I64: u8 = 6;
pub(crate) const BINARY: u8 = 8;
const LIST: u8 = 9;
pub(crate) const STRUCT: u8 = 12;
pub(crate) const INTEGER: u8 = I32;

/// A writer of one structure of the compact protocol. The fields are written in the order
/// of their numbers.
pub(crate) struct Thrift<'a, 'o> {
    pub(crate) output: &'a mut Output<'o>,
    /// The number of the last field of the structure that is written.
    last: i16,
}

impl<'a, 'o> Thrift<'a, 'o> {
    pub(crate) const fn new(output: &'a mut Output<'o>) -> Self {
        Self { output, last: 0 }
    }

    fn varint(&mut self, mut value: u64) -> Result<(), ParquetError> {
        let mut bytes = [0; 10];
        let mut length = 0;
        for byte in &mut bytes {
            let [low, ..] = value.to_le_bytes();
            value >>= 7;
            length += 1;
            *byte = (low & 0x7f) | u8::from(value != 0) << 7;
            if value == 0 {
                break;
            }
        }
        self.output.append(bytes.get(..length).unwrap_or_default())
    }

    fn signed(&mut self, value: i64) -> Result<(), ParquetError> {
        self.varint((value.cast_unsigned() << 1) ^ (value >> 63).cast_unsigned())
    }

    fn header(&mut self, id: i16, kind: u8) -> Result<(), ParquetError> {
        let delta = u8::try_from(id - self.last)
            .ok()
            .filter(|delta| (1..16).contains(delta));
        self.last = id;
        if let Some(delta) = delta {
            return self.output.append(&[delta << 4 | kind]);
        }
        self.output.append(&[kind])?;
        self.signed(i64::from(id))
    }

    pub(crate) fn boolean(&mut self, id: i16, value: bool) -> Result<(), ParquetError> {
        self.header(id, if value { TRUE } else { FALSE })
    }

    pub(crate) fn int8(&mut self, id: i16, value: u8) -> Result<(), ParquetError> {
        self.header(id, BYTE)?;
        self.output.append(&[value])
    }

    pub(crate) fn int32(&mut self, id: i16, value: i32) -> Result<(), ParquetError> {
        self.header(id, I32)?;
        self.signed(i64::from(value))
    }

    pub(crate) fn int64(&mut self, id: i16, value: i64) -> Result<(), ParquetError> {
        self.header(id, I64)?;
        self.signed(value)
    }

    pub(crate) fn string(&mut self, id: i16, value: &str) -> Result<(), ParquetError> {
        self.header(id, BINARY)?;
        self.element_string(value)
    }

    /// A string as an element of a list.
    pub(crate) fn element_string(&mut self, value: &str) -> Result<(), ParquetError> {
        self.varint(wide(value.len()))?;
        self.output.append(value.as_bytes())
    }

    /// An integer as an element of a list.
    pub(crate) fn element_int32(&mut self, value: i32) -> Result<(), ParquetError> {
        self.signed(i64::from(value))
    }

    /// The header of a field that holds a list of `count` elements of `element`.
    pub(crate) fn list(&mut self, id: i16, element: u8, count: usize) -> Result<(), ParquetError> {
        self.header(id, LIST)?;
        if let Some(count) = u8::try_from(count).ok().filter(|&count| count < 15) {
            return self.output.append(&[count << 4 | element]);
        }
        self.output.append(&[0xf0 | element])?;
        self.varint(wide(count))
    }

    /// A structure as an element of a list, whose fields `fill` writes.
    pub(crate) fn element(
        &mut self,
        fill: impl FnOnce(&mut Thrift<'_, 'o>) -> Result<(), ParquetError>,
    ) -> Result<(), ParquetError> {
        let mut inner = Thrift::new(self.output);
        fill(&mut inner)?;
        inner.output.append(&[0])
    }

    /// A field that holds a structure, whose fields `fill` writes.
    pub(crate) fn structure(
        &mut self,
        id: i16,
        fill: impl FnOnce(&mut Thrift<'_, 'o>) -> Result<(), ParquetError>,
    ) -> Result<(), ParquetError> {
        self.header(id, STRUCT)?;
        self.element(fill)
    }
}

/// Appends `levels`, each of `width` bits, as runs of one value and packed groups of eight.
/// A run of eight or more takes a run of its own.
pub(crate) fn hybrid(
    levels: impl Iterator<Item = u16> + Clone,
    width: u32,
    held: &mut Held,
    out: &mut Vec<u8>,
    offset: usize,
) -> Result<(), ParquetError> {
    let mut rest = levels;
    loop {
        let mut ahead = rest.clone();
        let Some(first) = ahead.next() else {
            return Ok(());
        };
        let mut run = 1_u64;
        let mut after = ahead.clone();
        while ahead.next() == Some(first) {
            run += 1;
            after = ahead.clone();
        }
        // The header of a run takes ten bytes at most.
        held.grow(out, 16, offset)?;
        if run >= 8 {
            varint(out, run << 1);
            // The deepest schema has levels below 256.
            let [low, _] = first.to_le_bytes();
            out.push(low);
            rest = after;
            continue;
        }
        // Groups of eight up to the next long run.
        let mut groups = 0_u64;
        let mut end = rest.clone();
        loop {
            groups += 1;
            let more = end.by_ref().take(8).count() == 8;
            let mut next = end.clone();
            let opening = next.next();
            if !more
                || opening.is_none()
                || next.take(7).filter(|&v| Some(v) == opening).count() == 7
            {
                break;
            }
        }
        varint(out, groups << 1 | 1);
        let (mut bits, mut filled) = (0_u32, 0_u32);
        for _ in 0..groups * 8 {
            bits |= u32::from(rest.next().unwrap_or(0)) << filled;
            filled += width;
            while filled >= 8 {
                let [low, ..] = bits.to_le_bytes();
                held.push(out, low, offset)?;
                bits >>= 8;
                filled -= 8;
            }
        }
    }
}

/// A varint into room that is reserved.
fn varint(out: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        let [low, ..] = value.to_le_bytes();
        out.push(low | 0x80);
        value >>= 7;
    }
    let [low, ..] = value.to_le_bytes();
    out.push(low);
}
