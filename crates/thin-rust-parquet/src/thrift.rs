// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The compact protocol of Apache Thrift, as far as the metadata of Parquet uses it.

use crate::error::ParquetError;
use crate::limits::{MAX_DEPTH, Meter, Total, wide};

/// The type of a field or of a list element.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    True,
    False,
    I8,
    I16,
    I32,
    I64,
    Double,
    Binary,
    List,
    Set,
    Map,
    Struct,
    Uuid,
}

impl Kind {
    const fn new(number: u8) -> Option<Self> {
        Some(match number {
            1 => Self::True,
            2 => Self::False,
            3 => Self::I8,
            4 => Self::I16,
            5 => Self::I32,
            6 => Self::I64,
            7 => Self::Double,
            8 => Self::Binary,
            9 => Self::List,
            10 => Self::Set,
            11 => Self::Map,
            12 => Self::Struct,
            13 => Self::Uuid,
            _ => return None,
        })
    }
}

/// A position in the metadata.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Decoder<'a> {
    bytes: &'a [u8],
    position: usize,
    /// The position of `bytes` in the file.
    base: usize,
}

impl<'a> Decoder<'a> {
    pub(crate) const fn new(bytes: &'a [u8], base: usize) -> Self {
        Self {
            bytes,
            position: 0,
            base,
        }
    }

    /// The position in the file.
    pub(crate) const fn offset(&self) -> usize {
        self.base + self.position
    }

    pub(crate) const fn is_empty(&self) -> bool {
        self.position == self.bytes.len()
    }

    const fn malformed(&self) -> ParquetError {
        ParquetError::MalformedMetadata {
            offset: self.offset(),
        }
    }

    fn take(&mut self, count: usize) -> Result<&'a [u8], ParquetError> {
        let rest = self.bytes.get(self.position..).unwrap_or_default();
        let taken = rest.get(..count).ok_or(self.malformed())?;
        self.position += count;
        Ok(taken)
    }

    fn byte(&mut self) -> Result<u8, ParquetError> {
        let byte = self.bytes.get(self.position).ok_or(self.malformed())?;
        self.position += 1;
        Ok(*byte)
    }

    fn unsigned(&mut self) -> Result<u64, ParquetError> {
        let mut value = 0_u64;
        for shift in (0..64).step_by(7) {
            let byte = self.byte()?;
            let bits = u64::from(byte & 0x7f);
            // The tenth byte holds the one bit that is left.
            if shift == 63 && bits > 1 {
                return Err(self.malformed());
            }
            value |= bits << shift;
            if byte & 0x80 == 0 {
                return Ok(value);
            }
        }
        Err(self.malformed())
    }

    fn signed(&mut self) -> Result<i64, ParquetError> {
        let value = self.unsigned()?;
        Ok((value >> 1).cast_signed() ^ -(value & 1).cast_signed())
    }

    /// An `i32` of a field whose header states `kind`.
    pub(crate) fn int32(&mut self, kind: Kind) -> Result<i32, ParquetError> {
        if kind != Kind::I32 {
            return Err(self.malformed());
        }
        let value = self.signed()?;
        i32::try_from(value).map_err(|_| self.malformed())
    }

    /// An `i64` of a field whose header states `kind`.
    pub(crate) fn int64(&mut self, kind: Kind) -> Result<i64, ParquetError> {
        if kind != Kind::I64 {
            return Err(self.malformed());
        }
        self.signed()
    }

    /// An `i64` that counts or positions something, and so is not negative.
    pub(crate) fn count(&mut self, kind: Kind) -> Result<u64, ParquetError> {
        let value = self.int64(kind)?;
        u64::try_from(value).map_err(|_| self.malformed())
    }

    pub(crate) fn int8(&mut self, kind: Kind) -> Result<i8, ParquetError> {
        if kind != Kind::I8 {
            return Err(self.malformed());
        }
        Ok(self.byte()?.cast_signed())
    }

    /// The value of a boolean field, which its header holds.
    pub(crate) const fn boolean(&self, kind: Kind) -> Result<bool, ParquetError> {
        match kind {
            Kind::True => Ok(true),
            Kind::False => Ok(false),
            _ => Err(self.malformed()),
        }
    }

    pub(crate) fn binary(&mut self, kind: Kind) -> Result<&'a [u8], ParquetError> {
        if kind != Kind::Binary {
            return Err(self.malformed());
        }
        let length = usize::try_from(self.unsigned()?).map_err(|_| self.malformed())?;
        self.take(length)
    }

    /// A string, whose bytes count against the limit of text.
    pub(crate) fn string(
        &mut self,
        kind: Kind,
        meter: &mut Meter,
    ) -> Result<&'a str, ParquetError> {
        let bytes = self.binary(kind)?;
        let offset = self.offset() - bytes.len();
        meter.charge(Total::Text, wide(bytes.len()), offset)?;
        core::str::from_utf8(bytes).map_err(|_| ParquetError::InvalidText { offset })
    }

    fn header(&mut self) -> Result<(Kind, usize), ParquetError> {
        let header = self.byte()?;
        let kind = Kind::new(header & 0x0f).ok_or(self.malformed())?;
        let count = match header >> 4 {
            15 => usize::try_from(self.unsigned()?).map_err(|_| self.malformed())?,
            short => usize::from(short),
        };
        // Each element takes a byte or more, so a count beyond the bytes is not valid.
        if count > self.bytes.len() - self.position {
            return Err(self.malformed());
        }
        Ok((kind, count))
    }

    /// The number of elements of a list of `element`, in a field whose header states
    /// `kind`. Each element is a step of work.
    pub(crate) fn list(
        &mut self,
        kind: Kind,
        element: Kind,
        meter: &mut Meter,
    ) -> Result<usize, ParquetError> {
        if kind != Kind::List {
            return Err(self.malformed());
        }
        let (found, count) = self.header()?;
        if found != element {
            return Err(self.malformed());
        }
        meter.charge(Total::Work, wide(count), self.offset())?;
        Ok(count)
    }

    /// Reads the fields of a structure. `read` gets the number and type of each field, and
    /// answers whether it has read the value. A value that it has not read is passed over,
    /// as the protocol asks of a field that a reader does not know.
    pub(crate) fn structure(
        &mut self,
        meter: &mut Meter,
        mut read: impl FnMut(&mut Self, i16, Kind, &mut Meter) -> Result<bool, ParquetError>,
    ) -> Result<(), ParquetError> {
        let mut last = 0_i16;
        let mut seen = 0_u64;
        while let Some((id, kind)) = self.field(last, meter)? {
            last = id;
            // A repeated field would leave two values to choose from.
            if let Ok(bit @ 0..64) = u32::try_from(id) {
                if seen & (1 << bit) != 0 {
                    return Err(self.malformed());
                }
                seen |= 1 << bit;
            }
            if !read(self, id, kind, meter)? {
                self.skip(kind, 0, meter)?;
            }
        }
        Ok(())
    }

    fn field(&mut self, last: i16, meter: &mut Meter) -> Result<Option<(i16, Kind)>, ParquetError> {
        let header = self.byte()?;
        if header == 0 {
            return Ok(None);
        }
        meter.charge(Total::Work, 1, self.offset())?;
        let kind = Kind::new(header & 0x0f).ok_or(self.malformed())?;
        let id = match header >> 4 {
            0 => i16::try_from(self.signed()?).map_err(|_| self.malformed())?,
            delta => last.checked_add(i16::from(delta)).ok_or(self.malformed())?,
        };
        Ok(Some((id, kind)))
    }

    /// Passes over the value of a field whose header states `kind`.
    pub(crate) fn skip(
        &mut self,
        kind: Kind,
        depth: usize,
        meter: &mut Meter,
    ) -> Result<(), ParquetError> {
        if depth > MAX_DEPTH {
            return Err(self.malformed());
        }
        match kind {
            Kind::True | Kind::False => {}
            Kind::I8 => {
                self.take(1)?;
            }
            Kind::I16 | Kind::I32 | Kind::I64 => {
                self.unsigned()?;
            }
            Kind::Double => {
                self.take(8)?;
            }
            Kind::Uuid => {
                self.take(16)?;
            }
            Kind::Binary => {
                self.binary(kind)?;
            }
            Kind::List | Kind::Set => {
                let (element, count) = self.header()?;
                meter.charge(Total::Work, wide(count), self.offset())?;
                for _ in 0..count {
                    self.skip_element(element, depth + 1, meter)?;
                }
            }
            Kind::Map => {
                let count = usize::try_from(self.unsigned()?).map_err(|_| self.malformed())?;
                if count > 0 {
                    let kinds = self.byte()?;
                    let key = Kind::new(kinds >> 4).ok_or(self.malformed())?;
                    let value = Kind::new(kinds & 0x0f).ok_or(self.malformed())?;
                    meter.charge(Total::Work, wide(count), self.offset())?;
                    for _ in 0..count {
                        self.skip_element(key, depth + 1, meter)?;
                        self.skip_element(value, depth + 1, meter)?;
                    }
                }
            }
            Kind::Struct => {
                let mut last = 0_i16;
                while let Some((id, kind)) = self.field(last, meter)? {
                    last = id;
                    self.skip(kind, depth + 1, meter)?;
                }
            }
        }
        Ok(())
    }

    /// A boolean element takes a byte, where a boolean field takes none.
    fn skip_element(
        &mut self,
        kind: Kind,
        depth: usize,
        meter: &mut Meter,
    ) -> Result<(), ParquetError> {
        if matches!(kind, Kind::True | Kind::False) {
            self.take(1)?;
            return Ok(());
        }
        self.skip(kind, depth, meter)
    }
}
