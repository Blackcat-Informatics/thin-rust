// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The schema of a stream: its fields with their types, and its metadata.

use alloc::vec::Vec;
use core::iter::FusedIterator;

use thin_rust_allocation::{Ceiling, Memory, StorageError};

use crate::error::ArrowError;
use crate::flatbuffer::{Table, Vector};
use crate::limits::{LimitKind, Meter, wide};
use crate::values::Fixed;

/// The unit of a time, a timestamp or a duration.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TimeUnit {
    /// Seconds.
    Second,
    /// Thousandths of a second.
    Millisecond,
    /// Millionths of a second.
    Microsecond,
    /// Billionths of a second.
    Nanosecond,
}

/// The unit of a calendar interval.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IntervalUnit {
    /// Whole months.
    YearMonth,
    /// Days and milliseconds.
    DayTime,
    /// Months, days and nanoseconds.
    MonthDayNano,
}

/// The type of the values of a field.
///
/// [`StreamReader::next_batch`](crate::StreamReader::next_batch) decodes every type but
/// `BinaryView`, `Utf8View`, `ListView`, `LargeListView`, `Union` and `RunEndEncoded`.
/// The schema reports those six as well.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum DataType<'a> {
    /// No value but null.
    Null,
    /// A signed 8-bit integer.
    Int8,
    /// A signed 16-bit integer.
    Int16,
    /// A signed 32-bit integer.
    Int32,
    /// A signed 64-bit integer.
    Int64,
    /// An unsigned 8-bit integer.
    UInt8,
    /// An unsigned 16-bit integer.
    UInt16,
    /// An unsigned 32-bit integer.
    UInt32,
    /// An unsigned 64-bit integer.
    UInt64,
    /// A 16-bit floating-point number.
    Float16,
    /// A 32-bit floating-point number.
    Float32,
    /// A 64-bit floating-point number.
    Float64,
    /// A truth value.
    Bool,
    /// Bytes, with 32-bit offsets.
    Binary,
    /// Bytes, with 64-bit offsets.
    LargeBinary,
    /// Bytes in the view layout.
    BinaryView,
    /// UTF-8 text, with 32-bit offsets.
    Utf8,
    /// UTF-8 text, with 64-bit offsets.
    LargeUtf8,
    /// UTF-8 text in the view layout.
    Utf8View,
    /// Bytes of one width for all values.
    FixedSizeBinary {
        /// The number of bytes.
        width: usize,
    },
    /// An integer that counts units of a power of ten.
    Decimal {
        /// The bits of the integer: 32, 64, 128 or 256.
        bits: u16,
        /// The number of decimal digits, from 1 to the most that the bits hold.
        precision: u8,
        /// The number of digits after the decimal point. It can be negative.
        scale: i32,
    },
    /// Days since 1970-01-01, in 32 bits.
    Date32,
    /// Milliseconds since 1970-01-01, in 64 bits.
    Date64,
    /// Seconds or milliseconds since midnight, in 32 bits.
    Time32(TimeUnit),
    /// Microseconds or nanoseconds since midnight, in 64 bits.
    Time64(TimeUnit),
    /// A 64-bit count of units since 1970-01-01.
    Timestamp {
        /// The unit.
        unit: TimeUnit,
        /// The time zone. With one, the count starts at midnight UTC. Without one, the
        /// zone is not known.
        timezone: Option<&'a str>,
    },
    /// A calendar interval.
    Interval(IntervalUnit),
    /// A 64-bit count of units.
    Duration(TimeUnit),
    /// Lists of the only child, with 32-bit offsets.
    List,
    /// Lists of the only child, with 64-bit offsets.
    LargeList,
    /// Lists of the only child in the view layout, with 32-bit offsets.
    ListView,
    /// Lists of the only child in the view layout, with 64-bit offsets.
    LargeListView,
    /// Lists of the only child that all have one length.
    FixedSizeList {
        /// The number of elements.
        length: usize,
    },
    /// One value of each child.
    Struct,
    /// Lists of entries. The only child is a [`DataType::Struct`] of a key and a value.
    Map {
        /// Whether the keys of each value are sorted.
        keys_sorted: bool,
    },
    /// A value of one of the children, of which there are at most 127.
    Union {
        /// Whether each child holds only its own values.
        dense: bool,
        /// The type number of each child, or none where the number is its position.
        type_ids: Option<Fixed<'a, i32>>,
    },
    /// Runs of equal values. The children are the ends of the runs and their values.
    RunEndEncoded,
}

impl DataType<'_> {
    /// Whether the reader decodes arrays of the type.
    pub(crate) const fn is_decoded(&self) -> bool {
        !matches!(
            self,
            Self::BinaryView
                | Self::Utf8View
                | Self::ListView
                | Self::LargeListView
                | Self::Union { .. }
                | Self::RunEndEncoded
        )
    }

    /// The number of buffers of an array of a decoded type.
    pub(crate) const fn buffers(&self) -> usize {
        match self {
            Self::Null => 0,
            Self::Struct | Self::FixedSizeList { .. } => 1,
            Self::Binary | Self::LargeBinary | Self::Utf8 | Self::LargeUtf8 => 3,
            _ => 2,
        }
    }

    /// Whether the type can have this number of children.
    pub(crate) const fn takes_children(&self, count: usize) -> bool {
        match self {
            Self::Struct => true,
            // The type numbers of a union are the signed bytes from 0 to 127, and the format
            // limits a union to 127 types.
            Self::Union { .. } => count <= 127,
            Self::List
            | Self::LargeList
            | Self::ListView
            | Self::LargeListView
            | Self::FixedSizeList { .. }
            | Self::Map { .. } => count == 1,
            Self::RunEndEncoded => count == 2,
            _ => count == 0,
        }
    }
}

/// How a field refers to a dictionary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DictionaryEncoding {
    id: i64,
    index_bits: u8,
    index_signed: bool,
    ordered: bool,
}

impl DictionaryEncoding {
    /// The number of the dictionary in the stream.
    #[must_use]
    pub const fn id(&self) -> i64 {
        self.id
    }

    /// The bits of an index: 8, 16, 32 or 64.
    #[must_use]
    pub const fn index_bits(&self) -> u8 {
        self.index_bits
    }

    /// Whether an index is a signed integer.
    #[must_use]
    pub const fn index_signed(&self) -> bool {
        self.index_signed
    }

    /// Whether the order of the dictionary has a meaning.
    #[must_use]
    pub const fn is_ordered(&self) -> bool {
        self.ordered
    }
}

/// The key and value pairs of a schema, a field or a batch, in their order. A key can
/// repeat.
#[derive(Clone, Debug)]
pub struct Metadata<'a> {
    pairs: Vector<'a>,
    next: usize,
}

impl<'a> Metadata<'a> {
    /// Checks every pair of the vector in `slot`.
    pub(crate) fn read(
        table: &Table<'a>,
        slot: usize,
        meter: &mut Meter,
    ) -> Result<Self, ArrowError> {
        let pairs = table.vector(slot, 4)?;
        meter.work(pairs.len(), pairs.offset())?;
        for index in 0..pairs.len() {
            let pair = pairs.table(index)?;
            let (key, value) = Self::pair(&pair)?;
            meter.text(key.len(), pair.offset())?;
            meter.text(value.len(), pair.offset())?;
        }
        Ok(Self { pairs, next: 0 })
    }

    fn pair(pair: &Table<'a>) -> Result<(&'a str, &'a [u8]), ArrowError> {
        let key = pair.text(0)?.unwrap_or_default();
        let value = pair.string(1)?.unwrap_or_default();
        Ok((key, value))
    }

    /// The value of the first pair with this key.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&'a [u8]> {
        self.clone()
            .find(|(found, _)| *found == key)
            .map(|(_, value)| value)
    }
}

/// Gives each key with its value. An absent key or value is empty. Writers store values
/// that are not text, so a value is given as its bytes.
impl<'a> Iterator for Metadata<'a> {
    type Item = (&'a str, &'a [u8]);

    fn next(&mut self) -> Option<Self::Item> {
        if self.next >= self.pairs.len() {
            return None;
        }
        // Every pair was checked when the metadata was read.
        let pair = self.pairs.table(self.next).ok()?;
        self.next += 1;
        Self::pair(&pair).ok()
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let left = self.pairs.len() - self.next;
        (left, Some(left))
    }
}

impl ExactSizeIterator for Metadata<'_> {}
impl FusedIterator for Metadata<'_> {}

/// Two lists are equal when their pairs are, wherever the input stores them.
impl PartialEq for Metadata<'_> {
    fn eq(&self, other: &Self) -> bool {
        Iterator::eq(self.clone(), other.clone())
    }
}

impl Eq for Metadata<'_> {}

/// One field in the flat list of a schema, in which each field precedes its children.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FieldRecord<'a> {
    name: &'a str,
    pub(crate) data_type: DataType<'a>,
    metadata: Metadata<'a>,
    pub(crate) dictionary: Option<DictionaryEncoding>,
    nullable: bool,
    /// The number of records after this one that are below it.
    pub(crate) below: usize,
}

/// One field of a schema, at any level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Field<'s, 'a> {
    record: &'s FieldRecord<'a>,
    below: &'s [FieldRecord<'a>],
}

impl<'s, 'a> Field<'s, 'a> {
    /// The name, which is empty where the stream has none. Names can repeat.
    #[must_use]
    pub const fn name(&self) -> &'a str {
        self.record.name
    }

    /// The type of the values. For a dictionary-encoded field it is the type of the
    /// values in the dictionary.
    #[must_use]
    pub const fn data_type(&self) -> DataType<'a> {
        self.record.data_type
    }

    /// Whether the schema declares that values can be null. The reader does not compare
    /// the declaration with the values.
    #[must_use]
    pub const fn is_nullable(&self) -> bool {
        self.record.nullable
    }

    /// The dictionary, if the field is dictionary-encoded.
    #[must_use]
    pub const fn dictionary(&self) -> Option<DictionaryEncoding> {
        self.record.dictionary
    }

    /// The metadata of the field.
    #[must_use]
    pub fn metadata(&self) -> Metadata<'a> {
        self.record.metadata.clone()
    }

    /// The fields one level below this one.
    #[must_use]
    pub const fn children(&self) -> Fields<'s, 'a> {
        Fields { rest: self.below }
    }
}

/// The fields of one level, in the order of the schema.
#[derive(Clone, Debug)]
pub struct Fields<'s, 'a> {
    pub(crate) rest: &'s [FieldRecord<'a>],
}

impl<'s, 'a> Iterator for Fields<'s, 'a> {
    type Item = Field<'s, 'a>;

    fn next(&mut self) -> Option<Self::Item> {
        let (record, rest) = self.rest.split_first()?;
        let (below, rest) = rest.split_at_checked(record.below)?;
        self.rest = rest;
        Some(Field { record, below })
    }
}

impl FusedIterator for Fields<'_, '_> {}

/// The schema of a stream. Names, time zones and metadata borrow from the input.
#[derive(Debug, PartialEq, Eq)]
pub struct Schema<'a> {
    pub(crate) records: Vec<FieldRecord<'a>>,
    metadata: Metadata<'a>,
}

impl<'a> Schema<'a> {
    /// The columns.
    #[must_use]
    pub fn fields(&self) -> Fields<'_, 'a> {
        Fields {
            rest: &self.records,
        }
    }

    /// The metadata of the schema.
    #[must_use]
    pub fn metadata(&self) -> Metadata<'a> {
        self.metadata.clone()
    }

    /// Reads the table `Schema`.
    pub(crate) fn read(table: &Table<'a>, meter: &mut Meter) -> Result<Self, ArrowError> {
        let offset = table.offset();
        match table.i16(0, 0)? {
            0 => {}
            1 => return Err(ArrowError::UnsupportedByteOrder { offset }),
            _ => return Err(ArrowError::MalformedMetadata { offset }),
        }
        let features = table.vector(3, 8)?;
        meter.work(features.len(), features.offset())?;
        // Dictionaries and compressed bodies are refused where they are used.
        if let Some(feature) = Fixed::<i64>::new(features.bytes())
            .iter()
            .find(|feature| !(0..=2).contains(feature))
        {
            return Err(ArrowError::UnsupportedFeature { offset, feature });
        }
        let metadata = Metadata::read(table, 2, meter)?;
        let columns = table.vector(1, 4)?;
        let mut count = 0;
        for index in 0..columns.len() {
            count_fields(&columns.table(index)?, 1, &mut count, meter)?;
        }
        let mut records = Vec::new();
        reserve(&mut records, count, 0, meter.limits.memory_bytes, offset)?;
        for index in 0..columns.len() {
            read_field(&columns.table(index)?, &mut records, meter)?;
        }
        Ok(Self { records, metadata })
    }

    /// The bytes that the records of the schema occupy.
    pub(crate) fn reserved(&self) -> usize {
        size_of_val(self.records.as_slice())
    }
}

/// Reserves `count` elements beside `held` bytes that the caller's account already has.
pub(crate) fn reserve<T>(
    values: &mut Vec<T>,
    count: usize,
    held: usize,
    limit: usize,
    offset: usize,
) -> Result<(), ArrowError> {
    Memory::resume(&mut Ceiling(limit), held)
        .reserve(values, count)
        .map_err(|error| match error {
            StorageError::AdmissionFailed => ArrowError::Limit {
                kind: LimitKind::Memory,
                limit: wide(limit),
                offset,
            },
            error => ArrowError::Storage { error },
        })
}

/// Counts a field and everything below it, and applies the limits to them.
fn count_fields(
    table: &Table<'_>,
    depth: usize,
    count: &mut usize,
    meter: &mut Meter,
) -> Result<(), ArrowError> {
    meter.depth(depth, table.offset())?;
    meter.field(table.offset())?;
    *count += 1;
    let children = table.vector(5, 4)?;
    for index in 0..children.len() {
        count_fields(&children.table(index)?, depth + 1, count, meter)?;
    }
    Ok(())
}

/// Appends a field and everything below it. [`count_fields`] has bounded the recursion.
fn read_field<'a>(
    table: &Table<'a>,
    records: &mut Vec<FieldRecord<'a>>,
    meter: &mut Meter,
) -> Result<(), ArrowError> {
    let field = records.len();
    let name = table.text(0)?.unwrap_or_default();
    meter.text(name.len(), table.offset())?;
    let children = table.vector(5, 4)?;
    let data_type = read_type(table, field, meter)?;
    if !data_type.takes_children(children.len()) {
        return Err(ArrowError::InvalidType { field });
    }
    if let DataType::Union {
        type_ids: Some(ids),
        ..
    } = data_type
        && !valid_type_ids(ids, children.len())
    {
        return Err(ArrowError::InvalidType { field });
    }
    records.push(FieldRecord {
        name,
        data_type,
        metadata: Metadata::read(table, 6, meter)?,
        dictionary: read_dictionary(table, field)?,
        nullable: table.bool(1)?,
        below: 0,
    });
    for index in 0..children.len() {
        read_field(&children.table(index)?, records, meter)?;
    }
    // The children are now in `records`, so their shapes can be checked. A map's entries
    // are a non-nullable struct of a non-nullable key and a value. Run ends are a signed
    // integer of 16, 32 or 64 bits.
    let below = records.len() - field - 1;
    let child = |index| records.get(field + 1 + index);
    match data_type {
        DataType::Map { .. } => {
            let entries = child(0);
            let subtree = entries.map_or(&[][..], |entries| {
                records
                    .get(field + 2..field + 2 + entries.below)
                    .unwrap_or_default()
            });
            let shaped = entries.is_some_and(|entries| {
                entries.data_type == DataType::Struct
                    && !entries.nullable
                    && Fields { rest: subtree }.count() == 2
                    && subtree.first().is_some_and(|key| !key.nullable)
            });
            if !shaped {
                return Err(ArrowError::InvalidType { field });
            }
        }
        DataType::RunEndEncoded => {
            let runs = child(0).map(|run_ends| run_ends.data_type);
            if !matches!(
                runs,
                Some(DataType::Int16 | DataType::Int32 | DataType::Int64)
            ) {
                return Err(ArrowError::InvalidType { field });
            }
        }
        _ => {}
    }
    if let Some(record) = records.get_mut(field) {
        record.below = below;
    }
    Ok(())
}

/// Whether a union's type numbers are one for each child, each from 0 to 127 and each
/// different from the others.
fn valid_type_ids(ids: Fixed<'_, i32>, children: usize) -> bool {
    if ids.len() != children {
        return false;
    }
    let mut seen: u128 = 0;
    ids.iter().all(|id| {
        let Ok(bit) = u32::try_from(id) else {
            return false;
        };
        let Some(mask) = 1_u128.checked_shl(bit) else {
            return false;
        };
        let fresh = bit < 128 && seen & mask == 0;
        seen |= mask;
        fresh
    })
}

fn read_dictionary(
    table: &Table<'_>,
    field: usize,
) -> Result<Option<DictionaryEncoding>, ArrowError> {
    let Some(dictionary) = table.table(4)? else {
        return Ok(None);
    };
    let (index_bits, index_signed) = match dictionary.table(1)? {
        Some(index) => (index.i32(0, 0)?, index.bool(1)?),
        None => (32, true),
    };
    let index_bits = match index_bits {
        8 => 8,
        16 => 16,
        32 => 32,
        64 => 64,
        _ => return Err(ArrowError::InvalidType { field }),
    };
    if dictionary.i16(3, 0)? != 0 {
        return Err(ArrowError::InvalidType { field });
    }
    Ok(Some(DictionaryEncoding {
        id: dictionary.i64(0)?,
        index_bits,
        index_signed,
        ordered: dictionary.bool(2)?,
    }))
}

/// Reads the union `Type`, whose number is in slot 2 and whose table is in slot 3.
fn read_type<'a>(
    field_table: &Table<'a>,
    field: usize,
    meter: &mut Meter,
) -> Result<DataType<'a>, ArrowError> {
    let kind = field_table.u8(2)?;
    let invalid = ArrowError::InvalidType { field };
    if kind == 0 || kind > 26 {
        return Err(ArrowError::UnknownType { field, kind });
    }
    let table = field_table.table(3)?.ok_or(invalid)?;
    let unit = |default| match table.i16(0, default)? {
        0 => Ok(TimeUnit::Second),
        1 => Ok(TimeUnit::Millisecond),
        2 => Ok(TimeUnit::Microsecond),
        3 => Ok(TimeUnit::Nanosecond),
        _ => Err(invalid),
    };
    let size = || usize::try_from(table.i32(0, 0)?).map_err(|_| invalid);
    Ok(match kind {
        2 => read_integer(&table)?.ok_or(invalid)?,
        3 => match table.i16(0, 0)? {
            0 => DataType::Float16,
            1 => DataType::Float32,
            2 => DataType::Float64,
            _ => return Err(invalid),
        },
        7 => read_decimal(&table)?.ok_or(invalid)?,
        8 => match table.i16(0, 1)? {
            0 => DataType::Date32,
            1 => DataType::Date64,
            _ => return Err(invalid),
        },
        9 => match (unit(1)?, table.i32(1, 32)?) {
            (unit @ (TimeUnit::Second | TimeUnit::Millisecond), 32) => DataType::Time32(unit),
            (unit @ (TimeUnit::Microsecond | TimeUnit::Nanosecond), 64) => DataType::Time64(unit),
            _ => return Err(invalid),
        },
        10 => {
            let timezone = table.text(1)?.filter(|zone| !zone.is_empty());
            meter.text(timezone.map_or(0, str::len), table.offset())?;
            DataType::Timestamp {
                unit: unit(0)?,
                timezone,
            }
        }
        11 => DataType::Interval(match table.i16(0, 0)? {
            0 => IntervalUnit::YearMonth,
            1 => IntervalUnit::DayTime,
            2 => IntervalUnit::MonthDayNano,
            _ => return Err(invalid),
        }),
        14 => {
            let dense = match table.i16(0, 0)? {
                0 => false,
                1 => true,
                _ => return Err(invalid),
            };
            let type_ids = table.vector(1, 4)?;
            meter.work(type_ids.len(), type_ids.offset())?;
            DataType::Union {
                dense,
                type_ids: (type_ids.len() != 0).then(|| Fixed::new(type_ids.bytes())),
            }
        }
        15 => DataType::FixedSizeBinary { width: size()? },
        16 => DataType::FixedSizeList { length: size()? },
        17 => DataType::Map {
            keys_sorted: table.bool(0)?,
        },
        18 => DataType::Duration(unit(1)?),
        _ => return plain_type(kind).ok_or(ArrowError::UnknownType { field, kind }),
    })
}

/// The types that have no parameters.
const fn plain_type(kind: u8) -> Option<DataType<'static>> {
    Some(match kind {
        1 => DataType::Null,
        4 => DataType::Binary,
        5 => DataType::Utf8,
        6 => DataType::Bool,
        12 => DataType::List,
        13 => DataType::Struct,
        19 => DataType::LargeBinary,
        20 => DataType::LargeUtf8,
        21 => DataType::LargeList,
        22 => DataType::RunEndEncoded,
        23 => DataType::BinaryView,
        24 => DataType::Utf8View,
        25 => DataType::ListView,
        26 => DataType::LargeListView,
        _ => return None,
    })
}

fn read_integer(table: &Table<'_>) -> Result<Option<DataType<'static>>, ArrowError> {
    Ok(Some(match (table.i32(0, 0)?, table.bool(1)?) {
        (8, true) => DataType::Int8,
        (16, true) => DataType::Int16,
        (32, true) => DataType::Int32,
        (64, true) => DataType::Int64,
        (8, false) => DataType::UInt8,
        (16, false) => DataType::UInt16,
        (32, false) => DataType::UInt32,
        (64, false) => DataType::UInt64,
        _ => return Ok(None),
    }))
}

/// The bits of a decimal, with the most digits for which every number fits in them.
pub(crate) const fn decimal_digits(bits: i32) -> Option<(u16, u8)> {
    Some(match bits {
        32 => (32, 9),
        64 => (64, 18),
        128 => (128, 38),
        256 => (256, 76),
        _ => return None,
    })
}

fn read_decimal(table: &Table<'_>) -> Result<Option<DataType<'static>>, ArrowError> {
    let Some((bits, digits)) = decimal_digits(table.i32(2, 128)?) else {
        return Ok(None);
    };
    let scale = table.i32(1, 0)?;
    Ok(u8::try_from(table.i32(0, 0)?)
        .ok()
        .filter(|precision| (1..=digits).contains(precision))
        .map(|precision| DataType::Decimal {
            bits,
            precision,
            scale,
        }))
}
