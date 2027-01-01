// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The data pages of a column chunk: their headers, levels and values.

use crate::error::ParquetError;
use crate::hybrid::Hybrid;
use crate::limits::{Meter, Total, wide};
use crate::schema::Physical;
use crate::thrift::{Decoder, Kind};

const PLAIN: i32 = 0;
const RLE: i32 = 3;

/// The kinds of page in a page header.
const DATA_PAGE: i32 = 0;
const DATA_PAGE_V2: i32 = 3;

/// What a column needs to read its pages.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Shape {
    pub(crate) column: usize,
    pub(crate) physical: Physical,
    pub(crate) definition: u16,
    pub(crate) repetition: u16,
}

/// The values of a page that are not yet taken.
#[derive(Clone, Copy, Debug)]
enum Stored<'a> {
    /// Values one after the other, with booleans packed from the low bit.
    Plain { rest: &'a [u8], bit: usize },
    /// Booleans in runs.
    Runs(Hybrid<'a>),
}

/// One page, from which slots are taken one at a time.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Page<'a> {
    /// The position of the header in the file.
    pub(crate) offset: usize,
    /// The slots that are not yet taken.
    pub(crate) left: u64,
    repetition: Hybrid<'a>,
    definition: Hybrid<'a>,
    values: Stored<'a>,
    /// The position of the first byte of the values in the file.
    position: usize,
    length: usize,
    /// Whether the next slot has to start a row.
    pub(crate) starts_row: bool,
    /// What a page of version 2 states about its slots.
    stated: Option<Stated>,
}

/// The counts of a page of version 2 that its slots have yet to account for.
#[derive(Clone, Copy, Debug)]
struct Stated {
    /// pyarrow leaves some null and empty lists out of this count, so the levels can give
    /// more nulls and not fewer.
    nulls: u64,
    rows: u64,
}

/// A value as a page stores it.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Raw<'a> {
    Boolean(bool),
    Int32(i32),
    Int64(i64),
    Int96([u8; 12]),
    Float(f32),
    Double(f64),
    Bytes(&'a [u8]),
}

#[derive(Clone, Copy, Debug, Default)]
struct DataHeader {
    slots: Option<i32>,
    encoding: Option<i32>,
    definition_encoding: Option<i32>,
    repetition_encoding: Option<i32>,
    definition_length: Option<i32>,
    repetition_length: Option<i32>,
    nulls: Option<i32>,
    rows: Option<i32>,
}

impl<'a> Page<'a> {
    /// Reads the header of the page at the start of `chunk`, which lies at `offset` in the
    /// file, and gives the page with the bytes after it.
    pub(crate) fn read(
        chunk: &'a [u8],
        offset: usize,
        shape: Shape,
        meter: &mut Meter,
    ) -> Result<(Self, &'a [u8]), ParquetError> {
        let invalid = ParquetError::InvalidPage { offset };
        let PageHeader {
            data: header,
            version2,
            size,
            length: header_length,
        } = page_header(chunk, offset, meter)?;
        let length = |value: Option<i32>| value.and_then(|value| usize::try_from(value).ok());
        let (body, rest) = chunk
            .get(header_length..)
            .and_then(|after| after.split_at_checked(size))
            .ok_or(invalid)?;
        let slots = length(header.slots).ok_or(invalid)?;
        meter.charge(Total::Decoded, wide(size), offset)?;
        meter.charge(Total::Cells, wide(slots), offset)?;
        meter.charge(Total::Work, wide(slots), offset)?;
        let mut sections = Sections {
            rest: body,
            offset,
            column: shape.column,
        };
        let stated = if version2 {
            Some(Stated {
                nulls: wide(length(header.nulls).ok_or(invalid)?),
                rows: wide(length(header.rows).ok_or(invalid)?),
            })
        } else {
            None
        };
        let (repetition, definition) = if version2 {
            let repetition = length(header.repetition_length).ok_or(invalid)?;
            let definition = length(header.definition_length).ok_or(invalid)?;
            (sections.take(repetition)?, sections.take(definition)?)
        } else {
            (
                sections.prefixed(shape.repetition, header.repetition_encoding)?,
                sections.prefixed(shape.definition, header.definition_encoding)?,
            )
        };
        let values = sections.rest;
        let stored = match (header.encoding.ok_or(invalid)?, shape.physical) {
            (PLAIN, _) => Stored::Plain {
                rest: values,
                bit: 0,
            },
            // Runs of booleans state their length in both versions of the page.
            (RLE, Physical::Boolean) => {
                let runs = sections.prefixed(1, Some(RLE))?;
                if !sections.rest.is_empty() {
                    return Err(invalid);
                }
                Stored::Runs(Hybrid::new(runs, 1))
            }
            (encoding, _) => {
                return Err(ParquetError::UnsupportedEncoding {
                    column: shape.column,
                    encoding,
                });
            }
        };
        let page = Self {
            offset,
            left: wide(slots),
            repetition: Hybrid::new(repetition, bits(shape.repetition)),
            definition: Hybrid::new(definition, bits(shape.definition)),
            values: stored,
            position: offset + header_length + size - values.len(),
            length: values.len(),
            starts_row: version2,
            stated,
        };
        Ok((page, rest))
    }

    /// Whether the page holds whole rows, as each page of version 2 does.
    pub(crate) const fn whole_rows(&self) -> bool {
        self.stated.is_some()
    }

    /// The levels of the next slot, as repetition and definition.
    pub(crate) fn levels(&mut self, shape: Shape) -> Result<(u16, u16), ParquetError> {
        let invalid = ParquetError::InvalidPage {
            offset: self.offset,
        };
        let level = |levels: &mut Hybrid<'_>, most: u16| {
            if most == 0 {
                return Ok(0);
            }
            levels
                .next()
                .and_then(|level| u16::try_from(level).ok())
                .filter(|&level| level <= most)
                .ok_or(invalid)
        };
        let repetition = level(&mut self.repetition, shape.repetition)?;
        let definition = level(&mut self.definition, shape.definition)?;
        if core::mem::take(&mut self.starts_row) && repetition != 0 {
            return Err(invalid);
        }
        if let Some(stated) = &mut self.stated {
            if repetition == 0 {
                stated.rows = stated.rows.checked_sub(1).ok_or(invalid)?;
            }
            if definition < shape.definition {
                stated.nulls = stated.nulls.saturating_sub(1);
            }
        }
        self.left -= 1;
        Ok((repetition, definition))
    }

    /// The next value, and its position in the file.
    pub(crate) fn value(&mut self, physical: Physical) -> Result<(Raw<'a>, usize), ParquetError> {
        let invalid = ParquetError::InvalidPage {
            offset: self.offset,
        };
        let (position, length) = (self.position, self.length);
        let (rest, bit) = match &mut self.values {
            Stored::Runs(runs) => {
                let value = runs.next().ok_or(invalid)?;
                return Ok((Raw::Boolean(value != 0), position));
            }
            Stored::Plain { rest, bit } => (rest, bit),
        };
        let at = position + length - rest.len();
        if physical == Physical::Boolean {
            let byte = rest.get(*bit / 8).ok_or(invalid)?;
            let value = byte & (1 << (*bit % 8)) != 0;
            *bit += 1;
            return Ok((Raw::Boolean(value), at));
        }
        let mut take = |count: usize| {
            let (taken, after) = rest.split_at_checked(count).ok_or(invalid)?;
            *rest = after;
            Ok::<_, ParquetError>(taken)
        };
        macro_rules! number {
            ($type:ty) => {{
                let bytes = take(size_of::<$type>())?;
                <$type>::from_le_bytes(bytes.try_into().map_err(|_| invalid)?)
            }};
        }
        let value = match physical {
            Physical::Boolean => return Err(invalid),
            Physical::Int32 => Raw::Int32(number!(i32)),
            Physical::Int64 => Raw::Int64(number!(i64)),
            Physical::Int96 => Raw::Int96(take(12)?.try_into().map_err(|_| invalid)?),
            Physical::Float => Raw::Float(number!(f32)),
            Physical::Double => Raw::Double(number!(f64)),
            Physical::ByteArray => {
                let length = number!(u32);
                Raw::Bytes(take(usize::try_from(length).map_err(|_| invalid)?)?)
            }
            Physical::FixedLenByteArray { width } => Raw::Bytes(take(width)?),
        };
        Ok((value, at))
    }

    /// Refuses a page that holds levels or values beyond those of its slots, or whose
    /// slots hold other rows or fewer nulls than it states.
    pub(crate) const fn finish(&self) -> Result<(), ParquetError> {
        let values = match self.values {
            Stored::Plain { rest, bit } => {
                if bit == 0 {
                    rest.is_empty()
                } else {
                    rest.len() == bit.div_ceil(8)
                }
            }
            Stored::Runs(runs) => runs.spent(),
        };
        let counted = match self.stated {
            Some(stated) => stated.rows == 0 && stated.nulls == 0,
            None => true,
        };
        if values && counted && self.repetition.spent() && self.definition.spent() {
            Ok(())
        } else {
            Err(ParquetError::InvalidPage {
                offset: self.offset,
            })
        }
    }
}

/// The bits that hold the levels up to `most`.
const fn bits(most: u16) -> u32 {
    most.bit_width()
}

/// The body of a page, from which its sections are taken in their order.
struct Sections<'a> {
    rest: &'a [u8],
    offset: usize,
    column: usize,
}

impl<'a> Sections<'a> {
    fn take(&mut self, count: usize) -> Result<&'a [u8], ParquetError> {
        let (taken, rest) = self
            .rest
            .split_at_checked(count)
            .ok_or(ParquetError::InvalidPage {
                offset: self.offset,
            })?;
        self.rest = rest;
        Ok(taken)
    }

    /// A section in runs that states its length in four bytes. A column whose levels are
    /// all zero stores none.
    fn prefixed(&mut self, most: u16, encoding: Option<i32>) -> Result<&'a [u8], ParquetError> {
        let invalid = ParquetError::InvalidPage {
            offset: self.offset,
        };
        // A section that the column stores no levels for is skipped, whatever encoding its
        // header names, because writers such as parquet-mr name `BIT_PACKED` for it.
        if most == 0 {
            return Ok(&[]);
        }
        let encoding = encoding.ok_or(invalid)?;
        if encoding != RLE {
            return Err(ParquetError::UnsupportedEncoding {
                column: self.column,
                encoding,
            });
        }
        let length = self.take(4)?.try_into().map_err(|_| invalid)?;
        let length = usize::try_from(u32::from_le_bytes(length)).map_err(|_| invalid)?;
        self.take(length)
    }
}

/// A page header: its data header and the bytes of the header and of the body.
struct PageHeader {
    data: DataHeader,
    version2: bool,
    size: usize,
    length: usize,
}

fn page_header(chunk: &[u8], offset: usize, meter: &mut Meter) -> Result<PageHeader, ParquetError> {
    let invalid = ParquetError::InvalidPage { offset };
    let mut decoder = Decoder::new(chunk, offset);
    let (mut kind, mut stated, mut size) = (None, None, None);
    let (mut first, mut second) = (None, None);
    decoder.structure(meter, |decoder, id, field, meter| {
        match id {
            1 => kind = Some(decoder.int32(field)?),
            2 => stated = Some(decoder.int32(field)?),
            3 => size = Some(decoder.int32(field)?),
            5 if field == Kind::Struct => first = Some(data_header(decoder, false, meter)?),
            8 if field == Kind::Struct => second = Some(data_header(decoder, true, meter)?),
            _ => return Ok(false),
        }
        Ok(true)
    })?;
    let kind = kind.ok_or(invalid)?;
    let (header, version2) = match kind {
        DATA_PAGE => (first, false),
        DATA_PAGE_V2 => (second, true),
        _ => return Err(ParquetError::UnsupportedPage { offset, kind }),
    };
    let header = header.ok_or(invalid)?;
    let length = |value: Option<i32>| value.and_then(|value| usize::try_from(value).ok());
    let size = length(size).ok_or(invalid)?;
    // The pages are not compressed, so both sizes are the same.
    if length(stated) != Some(size) {
        return Err(invalid);
    }
    Ok(PageHeader {
        data: header,
        version2,
        size,
        length: decoder.offset() - offset,
    })
}

fn data_header(
    decoder: &mut Decoder<'_>,
    version2: bool,
    meter: &mut Meter,
) -> Result<DataHeader, ParquetError> {
    let mut header = DataHeader::default();
    decoder.structure(meter, |decoder, id, kind, _| {
        match (version2, id) {
            (_, 1) => header.slots = Some(decoder.int32(kind)?),
            (true, 2) => header.nulls = Some(decoder.int32(kind)?),
            (true, 3) => header.rows = Some(decoder.int32(kind)?),
            (false, 2) | (true, 4) => header.encoding = Some(decoder.int32(kind)?),
            (false, 3) => header.definition_encoding = Some(decoder.int32(kind)?),
            (false, 4) => header.repetition_encoding = Some(decoder.int32(kind)?),
            (true, 5) => header.definition_length = Some(decoder.int32(kind)?),
            (true, 6) => header.repetition_length = Some(decoder.int32(kind)?),
            _ => return Ok(false),
        }
        Ok(true)
    })?;
    Ok(header)
}
