// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! One record batch: the checks of its arrays, and the batch that a caller sees.

use alloc::vec::Vec;

use crate::Metadata;
use crate::error::{ArrayFault, ArrowError};
use crate::flatbuffer::{Table, Vector};
use crate::limits::Meter;
use crate::schema::{DataType, FieldRecord, IntervalUnit};
use crate::values::{ArrayRecord, Columns, Fixed, Offsets, Stored, bit};

/// One record batch. Its values borrow from the input, and its description borrows from
/// the reader until the next batch is read.
#[derive(Clone, Debug)]
pub struct Batch<'s, 'a> {
    columns: Columns<'s, 'a>,
    metadata: Metadata<'a>,
    rows: usize,
}

impl<'s, 'a> Batch<'s, 'a> {
    pub(crate) const fn new(
        fields: &'s [FieldRecord<'a>],
        arrays: &'s [ArrayRecord<'a>],
        metadata: Metadata<'a>,
        rows: usize,
    ) -> Self {
        Self {
            columns: Columns {
                fields,
                arrays,
                window: None,
            },
            metadata,
            rows,
        }
    }

    /// The number of rows. A batch without columns can have rows.
    #[must_use]
    pub const fn rows(&self) -> usize {
        self.rows
    }

    /// The columns, in the order of the schema.
    #[must_use]
    pub fn columns(&self) -> Columns<'s, 'a> {
        self.columns.clone()
    }

    /// The metadata of the message that holds the batch.
    #[must_use]
    pub fn metadata(&self) -> Metadata<'a> {
        self.metadata.clone()
    }
}

/// The length that an array must have.
#[derive(Clone, Copy)]
enum Length {
    Exactly(usize),
    AtLeast(usize),
}

/// Checks the table `RecordBatch` and fills `arrays` with one record for each field.
pub(crate) fn read_batch<'a>(
    table: &Table<'a>,
    body: &'a [u8],
    body_offset: usize,
    fields: &[FieldRecord<'a>],
    arrays: &mut Vec<ArrayRecord<'a>>,
    meter: &mut Meter,
) -> Result<usize, ArrowError> {
    let offset = table.offset();
    let malformed = ArrowError::MalformedMetadata { offset };
    let rows = usize::try_from(table.i64(0)?).map_err(|_| malformed)?;
    if let Some(compression) = table.table(3)? {
        return Err(ArrowError::UnsupportedCompression {
            offset,
            codec: compression.u8(0)?,
        });
    }
    // No decoded type has a variable number of buffers.
    if table.vector(4, 8)?.len() != 0 {
        return Err(malformed);
    }
    let nodes = table.vector(1, 16)?;
    let buffers = table.vector(2, 16)?;
    if nodes.len() != fields.len() {
        return Err(ArrowError::ArrayCount {
            offset: nodes.offset(),
            expected: fields.len(),
            found: nodes.len(),
        });
    }
    let expected = fields.iter().map(|field| field.data_type.buffers()).sum();
    if buffers.len() != expected {
        return Err(ArrowError::BufferCount {
            offset: buffers.offset(),
            expected,
            found: buffers.len(),
        });
    }
    meter.work(nodes.len(), nodes.offset())?;
    meter.work(buffers.len(), buffers.offset())?;
    meter.rows(rows, offset)?;
    arrays.clear();
    let mut reader = BatchReader {
        nodes,
        buffers,
        next_buffer: 0,
        body,
        body_offset,
        fields,
        arrays,
        meter,
    };
    while reader.arrays.len() < fields.len() {
        reader.array(Length::Exactly(rows))?;
    }
    Ok(rows)
}

struct BatchReader<'r, 'a> {
    nodes: Vector<'a>,
    buffers: Vector<'a>,
    next_buffer: usize,
    body: &'a [u8],
    body_offset: usize,
    fields: &'r [FieldRecord<'a>],
    /// The arrays so far. Its length is the index of the next field, and the reader of
    /// the schema has reserved one element for each field.
    arrays: &'r mut Vec<ArrayRecord<'a>>,
    meter: &'r mut Meter,
}

/// The bytes of a buffer, and the positions of the bytes and of their description.
#[derive(Clone, Copy)]
struct Part<'a> {
    bytes: &'a [u8],
    offset: usize,
    described: usize,
}

impl<'a> BatchReader<'_, 'a> {
    /// Two consecutive 64-bit numbers, with their position in the input.
    fn pair(entries: &Vector<'a>, index: usize) -> (i64, i64, usize) {
        let numbers = Fixed::<i64>::new(entries.bytes());
        // The counts were compared, so neither number is absent.
        let first = numbers.get(index * 2).unwrap_or(-1);
        let second = numbers.get(index * 2 + 1).unwrap_or(-1);
        (first, second, entries.offset() + index * 16)
    }

    fn fault(field: usize, fault: ArrayFault, offset: usize) -> ArrowError {
        ArrowError::InvalidArray {
            field,
            fault,
            offset,
        }
    }

    fn buffer(&mut self, field: usize) -> Result<Part<'a>, ArrowError> {
        let (start, length, described) = Self::pair(&self.buffers, self.next_buffer);
        self.next_buffer += 1;
        let range = Self::fault(field, ArrayFault::BufferRange, described);
        let start = usize::try_from(start).map_err(|_| range)?;
        let length = usize::try_from(length).map_err(|_| range)?;
        if !start.is_multiple_of(8) {
            return Err(ArrowError::Misaligned { offset: described });
        }
        let bytes = start
            .checked_add(length)
            .and_then(|end| self.body.get(start..end))
            .ok_or(range)?;
        self.meter.decoded(length, described)?;
        Ok(Part {
            bytes,
            offset: self.body_offset + start,
            described,
        })
    }

    /// The first `length` bytes of a buffer, which can be longer.
    fn cut(field: usize, part: Part<'a>, length: Option<usize>) -> Result<&'a [u8], ArrowError> {
        length
            .and_then(|length| part.bytes.get(..length))
            .ok_or(Self::fault(field, ArrayFault::BufferLength, part.described))
    }

    /// Reads the next array and everything below it. The schema has bounded the depth.
    fn array(&mut self, required: Length) -> Result<(), ArrowError> {
        let field = self.arrays.len();
        let Some(record) = self.fields.get(field) else {
            return Ok(());
        };
        let data_type = record.data_type;
        let (length, null_count, described) = Self::pair(&self.nodes, field);
        let wrong_length = Self::fault(field, ArrayFault::Length, described);
        let wrong_nulls = Self::fault(field, ArrayFault::NullCount, described);
        let length = usize::try_from(length).map_err(|_| wrong_length)?;
        let null_count = usize::try_from(null_count).map_err(|_| wrong_nulls)?;
        let fits = match required {
            Length::Exactly(required) => length == required,
            Length::AtLeast(required) => length >= required,
        };
        if !fits {
            return Err(wrong_length);
        }
        self.meter.cells(length, described)?;
        let mut array = ArrayRecord {
            length,
            validity: None,
            offsets: &[],
            base: 0,
            values: Stored::Bytes(&[]),
        };
        if data_type == DataType::Null {
            // Every slot of a null array is null.
            if null_count != length {
                return Err(wrong_nulls);
            }
        } else {
            let bitmap = self.buffer(field)?;
            array.validity = Self::validity(field, bitmap, length, null_count, wrong_nulls)?;
        }
        let mut child = None;
        match data_type {
            DataType::Null => {}
            DataType::Struct => child = Some(Length::Exactly(length)),
            DataType::FixedSizeList { length: size } => {
                let slots = length.checked_mul(size).ok_or(wrong_length)?;
                child = Some(Length::AtLeast(slots));
            }
            DataType::Bool => {
                let part = self.buffer(field)?;
                array.values = Stored::Bytes(Self::cut(field, part, Some(length.div_ceil(8)))?);
            }
            DataType::List | DataType::Map { .. } => {
                let (offsets, _, last) = self.offsets(field, length, 4)?;
                array.offsets = offsets;
                child = Some(Length::AtLeast(last));
            }
            DataType::LargeList => {
                let (offsets, _, last) = self.offsets(field, length, 8)?;
                array.offsets = offsets;
                child = Some(Length::AtLeast(last));
            }
            DataType::Binary => self.variable(field, &mut array, 4, false)?,
            DataType::LargeBinary => self.variable(field, &mut array, 8, false)?,
            DataType::Utf8 => self.variable(field, &mut array, 4, true)?,
            DataType::LargeUtf8 => self.variable(field, &mut array, 8, true)?,
            _ => {
                let width = width(&data_type).ok_or(ArrowError::UnsupportedType { field })?;
                let part = self.buffer(field)?;
                array.values = Stored::Bytes(Self::cut(field, part, length.checked_mul(width))?);
            }
        }
        let end = field + 1 + record.below;
        self.arrays.push(array);
        while self.arrays.len() < end {
            // A type without children has no records below it.
            self.array(child.unwrap_or(Length::AtLeast(0)))?;
        }
        Ok(())
    }

    /// Compares the bitmap with the null count, and gives it where some slot is null.
    fn validity(
        field: usize,
        bitmap: Part<'a>,
        length: usize,
        null_count: usize,
        wrong: ArrowError,
    ) -> Result<Option<&'a [u8]>, ArrowError> {
        if bitmap.bytes.is_empty() {
            return if null_count == 0 {
                Ok(None)
            } else {
                Err(wrong)
            };
        }
        let bytes = Self::cut(field, bitmap, Some(length.div_ceil(8)))?;
        if length - valid_slots(bytes, length) != null_count {
            return Err(wrong);
        }
        Ok((null_count != 0).then_some(bytes))
    }

    /// The offsets of an array, with the first and the last of them.
    fn offsets(
        &mut self,
        field: usize,
        length: usize,
        width: usize,
    ) -> Result<(&'a [u8], usize, usize), ArrowError> {
        let part = self.buffer(field)?;
        // Writers can leave out the one offset of an array without slots.
        if length == 0 && part.bytes.is_empty() {
            return Ok((&[], 0, 0));
        }
        let size = length
            .checked_add(1)
            .and_then(|count| count.checked_mul(width));
        let bytes = Self::cut(field, part, size)?;
        let ordered = if width == 4 {
            ascending(Fixed::<i32>::new(bytes).iter())
        } else {
            ascending(Fixed::<i64>::new(bytes).iter())
        };
        let offsets = Offsets::new(bytes, width);
        match (offsets.get(0), offsets.get(length)) {
            (Some(first), Some(last)) if ordered => Ok((bytes, first, last)),
            _ => Err(Self::fault(field, ArrayFault::Offsets, part.described)),
        }
    }

    /// The offsets and values of byte strings or texts.
    fn variable(
        &mut self,
        field: usize,
        array: &mut ArrayRecord<'a>,
        width: usize,
        text: bool,
    ) -> Result<(), ArrowError> {
        let (offsets, first, last) = self.offsets(field, array.length, width)?;
        let part = self.buffer(field)?;
        let bytes = part.bytes.get(first..last).ok_or(Self::fault(
            field,
            ArrayFault::Offsets,
            part.described,
        ))?;
        array.offsets = offsets;
        array.base = first;
        array.values = Stored::Bytes(bytes);
        if text {
            self.meter.text(bytes.len(), part.offset + first)?;
            self.meter.work(bytes.len(), part.offset + first)?;
            if let Some(whole) = whole_text(array, bytes, width) {
                array.values = Stored::Text(whole);
            } else {
                check_each_text(array, bytes, width, part.offset)?;
            }
        }
        Ok(())
    }
}

/// The values as one text, if they are UTF-8 together and every offset is at the start
/// of a character.
fn whole_text<'a>(array: &ArrayRecord<'a>, bytes: &'a [u8], width: usize) -> Option<&'a str> {
    let text = core::str::from_utf8(bytes).ok()?;
    let offsets = Offsets::new(array.offsets, width);
    let cut = |index| {
        offsets
            .get(index)
            .is_some_and(|offset| text.is_char_boundary(offset - array.base))
    };
    (text.is_ascii() || (0..=array.length).all(cut)).then_some(text)
}

/// Checks each value that is not null. The bytes of a null slot can be anything.
fn check_each_text(
    array: &ArrayRecord<'_>,
    bytes: &[u8],
    width: usize,
    values_offset: usize,
) -> Result<(), ArrowError> {
    let offsets = Offsets::new(array.offsets, width);
    for index in 0..array.length {
        let valid = array
            .validity
            .is_none_or(|bitmap| bit(bitmap, index).unwrap_or_default());
        let (Some(start), Some(end)) = (offsets.get(index), offsets.get(index + 1)) else {
            continue;
        };
        let value = bytes.get(start - array.base..end - array.base);
        if valid && value.is_none_or(|value| core::str::from_utf8(value).is_err()) {
            return Err(ArrowError::InvalidText {
                offset: values_offset + start,
            });
        }
    }
    Ok(())
}

/// Whether the numbers start at zero or more and never decrease.
fn ascending<T: PartialOrd + Default>(numbers: impl Iterator<Item = T>) -> bool {
    let mut last = T::default();
    let mut ordered = true;
    for number in numbers {
        ordered &= number >= last;
        last = number;
    }
    ordered
}

/// The number of ones in the first `length` bits.
fn valid_slots(bitmap: &[u8], length: usize) -> usize {
    let (whole, rest) = bitmap.split_at_checked(length / 8).unwrap_or((bitmap, &[]));
    let (words, bytes) = whole.as_chunks::<8>();
    let mut ones = 0;
    for word in words {
        ones += u64::from_le_bytes(*word).count_ones() as usize;
    }
    for byte in bytes {
        ones += byte.count_ones() as usize;
    }
    let partial = rest
        .first()
        .map_or(0, |byte| byte & !(0xff << (length % 8)));
    ones + partial.count_ones() as usize
}

/// The bytes of one value, for a type whose values all have one width.
const fn width(data_type: &DataType<'_>) -> Option<usize> {
    Some(match data_type {
        DataType::Int8 | DataType::UInt8 => 1,
        DataType::Int16 | DataType::UInt16 | DataType::Float16 => 2,
        DataType::Int32
        | DataType::UInt32
        | DataType::Float32
        | DataType::Date32
        | DataType::Time32(_)
        | DataType::Interval(IntervalUnit::YearMonth) => 4,
        DataType::Int64
        | DataType::UInt64
        | DataType::Float64
        | DataType::Date64
        | DataType::Time64(_)
        | DataType::Timestamp { .. }
        | DataType::Duration(_)
        | DataType::Interval(IntervalUnit::DayTime) => 8,
        DataType::Interval(IntervalUnit::MonthDayNano) => 16,
        DataType::Decimal { bits, .. } => *bits as usize / 8,
        DataType::FixedSizeBinary { width } => *width,
        _ => return None,
    })
}
