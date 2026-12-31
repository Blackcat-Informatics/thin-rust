// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The arrays of a batch as borrowed views.
//!
//! The arrays of a batch form a flat list beside the flat list of fields, in the same
//! order. A view is a window on one record of each list.

use core::iter::FusedIterator;
use core::marker::PhantomData;

use crate::schema::{DataType, Field, FieldRecord, IntervalUnit};

/// The days and milliseconds of a calendar interval.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct DayTime {
    /// The days.
    pub days: i32,
    /// The milliseconds.
    pub milliseconds: i32,
}

/// The months, days and nanoseconds of a calendar interval. Each part has its own sign.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct MonthDayNano {
    /// The months.
    pub months: i32,
    /// The days.
    pub days: i32,
    /// The nanoseconds.
    pub nanoseconds: i64,
}

mod sealed {
    /// A value of one width that is stored in little-endian order.
    pub trait Element: Copy {
        /// The number of bytes.
        const WIDTH: usize;
        /// The form of the value.
        const KIND: ElementKind;
        /// Reads the first `WIDTH` bytes.
        fn read(bytes: &[u8]) -> Option<Self>;
        /// Writes the first `WIDTH` bytes.
        fn write(self, bytes: &mut [u8]);
    }

    /// The forms of the values of one width.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum ElementKind {
        /// `i8`.
        I8,
        /// `i16`.
        I16,
        /// `i32`.
        I32,
        /// `i64`.
        I64,
        /// `i128`.
        I128,
        /// `u8`.
        U8,
        /// `u16`.
        U16,
        /// `u32`.
        U32,
        /// `u64`.
        U64,
        /// `f32`.
        F32,
        /// `f64`.
        F64,
        /// `DayTime`.
        DayTime,
        /// `MonthDayNano`.
        MonthDayNano,
    }
}
pub(crate) use sealed::{Element, ElementKind};

macro_rules! elements {
    ($($type:ty: $kind:ident),*) => {$(
        impl Element for $type {
            const WIDTH: usize = size_of::<$type>();
            const KIND: ElementKind = ElementKind::$kind;
            fn read(bytes: &[u8]) -> Option<Self> {
                bytes.first_chunk().map(|bytes| Self::from_le_bytes(*bytes))
            }
            fn write(self, bytes: &mut [u8]) {
                if let Some(bytes) = bytes.first_chunk_mut() {
                    *bytes = self.to_le_bytes();
                }
            }
        }
    )*};
}
elements!(
    i8: I8, i16: I16, i32: I32, i64: I64, i128: I128,
    u8: U8, u16: U16, u32: U32, u64: U64, f32: F32, f64: F64
);

impl Element for DayTime {
    const WIDTH: usize = 8;
    const KIND: ElementKind = ElementKind::DayTime;
    fn read(bytes: &[u8]) -> Option<Self> {
        Some(Self {
            days: i32::read(bytes)?,
            milliseconds: i32::read(bytes.get(4..)?)?,
        })
    }
    fn write(self, bytes: &mut [u8]) {
        if let Some((days, milliseconds)) = bytes.split_at_mut_checked(4) {
            self.days.write(days);
            self.milliseconds.write(milliseconds);
        }
    }
}

impl Element for MonthDayNano {
    const WIDTH: usize = 16;
    const KIND: ElementKind = ElementKind::MonthDayNano;
    fn read(bytes: &[u8]) -> Option<Self> {
        Some(Self {
            months: i32::read(bytes)?,
            days: i32::read(bytes.get(4..)?)?,
            nanoseconds: i64::read(bytes.get(8..)?)?,
        })
    }
    fn write(self, bytes: &mut [u8]) {
        if let Some((calendar, nanoseconds)) = bytes.split_at_mut_checked(8) {
            let Self { months, days, .. } = self;
            DayTime {
                days: months,
                milliseconds: days,
            }
            .write(calendar);
            self.nanoseconds.write(nanoseconds);
        }
    }
}

/// Values of one width. The value of a null slot has no meaning.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fixed<'a, T> {
    bytes: &'a [u8],
    element: PhantomData<T>,
}

impl<'a, T: Element> Fixed<'a, T> {
    pub(crate) const fn new(bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            element: PhantomData,
        }
    }

    /// The number of slots.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.bytes.len() / T::WIDTH
    }

    /// Whether there are no slots.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    /// The value of slot `index`, or none beyond the last slot.
    #[must_use]
    pub fn get(&self, index: usize) -> Option<T> {
        T::read(self.bytes.get(index.checked_mul(T::WIDTH)?..)?)
    }

    /// The values in their order.
    pub fn iter(&self) -> impl ExactSizeIterator<Item = T> + DoubleEndedIterator + use<'a, T>
    where
        T: Default,
    {
        // Each chunk has the full width, so the default is never taken.
        self.bytes
            .chunks_exact(T::WIDTH)
            .map(|bytes| T::read(bytes).unwrap_or_default())
    }

    /// The stored bytes, in little-endian order.
    #[must_use]
    pub const fn as_bytes(&self) -> &'a [u8] {
        self.bytes
    }
}

/// Truth values, one bit each. The value of a null slot has no meaning.
#[derive(Clone, Copy, Debug)]
pub struct Bits<'a> {
    bytes: &'a [u8],
    start: usize,
    length: usize,
}

impl<'a> Bits<'a> {
    /// The number of slots.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.length
    }

    /// Whether there are no slots.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.length == 0
    }

    /// The value of slot `index`, or none beyond the last slot.
    #[must_use]
    pub fn get(&self, index: usize) -> Option<bool> {
        if index >= self.length {
            return None;
        }
        bit(self.bytes, self.start + index)
    }

    /// The values in their order.
    pub fn iter(&self) -> impl ExactSizeIterator<Item = bool> + DoubleEndedIterator + use<'a> {
        let (bytes, start) = (self.bytes, self.start);
        (0..self.length).map(move |index| bit(bytes, start + index).unwrap_or_default())
    }
}

pub(crate) fn bit(bytes: &[u8], index: usize) -> Option<bool> {
    bytes
        .get(index / 8)
        .map(|byte| byte & (1 << (index % 8)) != 0)
}

/// The offsets of an array whose values differ in length.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Offsets<'a> {
    bytes: &'a [u8],
    width: usize,
}

impl<'a> Offsets<'a> {
    pub(crate) const fn new(bytes: &'a [u8], width: usize) -> Self {
        Self { bytes, width }
    }

    /// The offset at `index`. The reader has checked each one of the array.
    pub(crate) fn get(&self, index: usize) -> Option<usize> {
        let bytes = self.bytes.get(index.checked_mul(self.width)?..)?;
        if self.width == 4 {
            usize::try_from(i32::read(bytes)?).ok()
        } else {
            usize::try_from(i64::read(bytes)?).ok()
        }
    }
}

/// Where the slots of an array are in its values.
#[derive(Clone, Copy, Debug)]
enum Bounds<'a> {
    Offsets(Offsets<'a>),
    Size(usize),
}

impl Bounds<'_> {
    /// The start and the end of a slot. The reader has checked them for the whole array.
    fn of(&self, index: usize) -> Option<(usize, usize)> {
        Some(match self {
            Self::Offsets(offsets) => (offsets.get(index)?, offsets.get(index + 1)?),
            Self::Size(size) => (index * size, (index + 1) * size),
        })
    }
}

/// The values of an array after they were checked.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Stored<'a> {
    Bytes(&'a [u8]),
    /// The whole range is UTF-8, so a value is cut from it without another check.
    Text(&'a str),
}

/// One array in the flat list of a batch.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ArrayRecord<'a> {
    pub(crate) length: usize,
    /// None where every slot is valid.
    pub(crate) validity: Option<&'a [u8]>,
    pub(crate) offsets: &'a [u8],
    /// The offset at which `values` starts.
    pub(crate) base: usize,
    pub(crate) values: Stored<'a>,
}

/// Byte strings, of any length or all of one width. The value of a null slot has no meaning.
#[derive(Clone, Copy, Debug)]
pub struct Binary<'a> {
    bounds: Bounds<'a>,
    start: usize,
    length: usize,
    base: usize,
    values: &'a [u8],
}

impl<'a> Binary<'a> {
    /// The number of slots.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.length
    }

    /// Whether there are no slots.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.length == 0
    }

    /// The value of slot `index`, or none beyond the last slot.
    #[must_use]
    pub fn get(&self, index: usize) -> Option<&'a [u8]> {
        if index >= self.length {
            return None;
        }
        let (start, end) = self.bounds.of(self.start + index)?;
        self.values.get(start - self.base..end - self.base)
    }

    /// The values in their order.
    pub fn iter(&self) -> impl ExactSizeIterator<Item = &'a [u8]> + DoubleEndedIterator + use<'a> {
        let values = *self;
        (0..self.length).map(move |index| values.get(index).unwrap_or_default())
    }
}

/// Texts. The value of a null slot has no meaning, and it is empty where its bytes are
/// not UTF-8.
#[derive(Clone, Copy, Debug)]
pub struct Text<'a> {
    bytes: Binary<'a>,
    /// The values as one text, where all of them together are UTF-8.
    whole: Option<&'a str>,
}

impl<'a> Text<'a> {
    /// The number of slots.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.bytes.length
    }

    /// Whether there are no slots.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.bytes.length == 0
    }

    /// The value of slot `index`, or none beyond the last slot.
    #[must_use]
    pub fn get(&self, index: usize) -> Option<&'a str> {
        let Some(whole) = self.whole else {
            let bytes = self.bytes.get(index)?;
            return Some(core::str::from_utf8(bytes).unwrap_or_default());
        };
        if index >= self.bytes.length {
            return None;
        }
        let (start, end) = self.bytes.bounds.of(self.bytes.start + index)?;
        let base = self.bytes.base;
        Some(whole.get(start - base..end - base).unwrap_or_default())
    }

    /// The values in their order.
    pub fn iter(&self) -> impl ExactSizeIterator<Item = &'a str> + DoubleEndedIterator + use<'a> {
        let values = *self;
        (0..self.bytes.length).map(move |index| values.get(index).unwrap_or_default())
    }
}

/// Lists, each a window on one array of elements. The list of a null slot has no
/// meaning.
#[derive(Clone, Copy, Debug)]
pub struct Lists<'s, 'a> {
    elements: Array<'s, 'a>,
    bounds: Bounds<'a>,
    start: usize,
    length: usize,
}

impl<'s, 'a> Lists<'s, 'a> {
    /// The number of slots.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.length
    }

    /// Whether there are no slots.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.length == 0
    }

    /// The elements of slot `index`, or none beyond the last slot.
    #[must_use]
    pub fn get(&self, index: usize) -> Option<Array<'s, 'a>> {
        if index >= self.length {
            return None;
        }
        let (start, end) = self.bounds.of(self.start + index)?;
        Some(self.elements.window(start, end - start))
    }

    /// The lists in their order. A caller can stop after any of them.
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = Array<'s, 'a>> + use<'s, 'a> {
        let lists = *self;
        (0..self.length).filter_map(move |index| lists.get(index))
    }
}

/// The values of an array in the form in which the batch stores them. The
/// [type of the field](Field::data_type) states what they mean.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum Values<'s, 'a> {
    /// No values: every slot is null.
    Null,
    /// The values of `Bool`.
    Bool(Bits<'a>),
    /// The values of `Int8`.
    I8(Fixed<'a, i8>),
    /// The values of `Int16`.
    I16(Fixed<'a, i16>),
    /// The values of `Int32`, `Date32`, `Time32`, 32-bit decimals and intervals of
    /// months.
    I32(Fixed<'a, i32>),
    /// The values of `Int64`, `Date64`, `Time64`, `Timestamp`, `Duration` and 64-bit
    /// decimals.
    I64(Fixed<'a, i64>),
    /// The values of 128-bit decimals.
    I128(Fixed<'a, i128>),
    /// The values of `UInt8`.
    U8(Fixed<'a, u8>),
    /// The values of `UInt16`.
    U16(Fixed<'a, u16>),
    /// The values of `UInt32`.
    U32(Fixed<'a, u32>),
    /// The values of `UInt64`.
    U64(Fixed<'a, u64>),
    /// The bits of the values of `Float16`.
    F16(Fixed<'a, u16>),
    /// The values of `Float32`.
    F32(Fixed<'a, f32>),
    /// The values of `Float64`.
    F64(Fixed<'a, f64>),
    /// Intervals of days and milliseconds.
    DayTime(Fixed<'a, DayTime>),
    /// Intervals of months, days and nanoseconds.
    MonthDayNano(Fixed<'a, MonthDayNano>),
    /// The values of `FixedSizeBinary`, and 256-bit decimals as 32 bytes in little-endian
    /// order.
    FixedBinary(Binary<'a>),
    /// The values of `Binary` and `LargeBinary`.
    Binary(Binary<'a>),
    /// The values of `Utf8` and `LargeUtf8`.
    Text(Text<'a>),
    /// The values of `List`, `LargeList`, `FixedSizeList` and `Map`.
    Lists(Lists<'s, 'a>),
    /// The values of `Struct`: one array for each child.
    Struct(Columns<'s, 'a>),
}

/// One array of a batch, or the part of one that a list or a struct selects.
#[derive(Clone, Copy, Debug)]
pub struct Array<'s, 'a> {
    field: Field<'s, 'a>,
    record: &'s ArrayRecord<'a>,
    below: Below<'s, 'a>,
    start: usize,
    length: usize,
}

/// The records of the fields and arrays below an array.
#[derive(Clone, Copy, Debug)]
struct Below<'s, 'a> {
    fields: &'s [FieldRecord<'a>],
    arrays: &'s [ArrayRecord<'a>],
}

impl<'s, 'a> Array<'s, 'a> {
    /// The field that the array belongs to.
    #[must_use]
    pub const fn field(&self) -> Field<'s, 'a> {
        self.field
    }

    /// The number of slots.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.length
    }

    /// Whether there are no slots.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.length == 0
    }

    /// Whether slot `index` has a value. It is false beyond the last slot.
    #[must_use]
    pub fn is_valid(&self, index: usize) -> bool {
        index < self.length
            && self.field.data_type() != DataType::Null
            && self
                .record
                .validity
                .is_none_or(|bitmap| bit(bitmap, self.start + index).unwrap_or_default())
    }

    /// Whether every slot is known to have a value. It can be false for a part of an
    /// array without nulls when another part has some.
    #[must_use]
    pub fn all_valid(&self) -> bool {
        self.length == 0
            || (self.record.validity.is_none() && self.field.data_type() != DataType::Null)
    }

    const fn window(mut self, start: usize, length: usize) -> Self {
        self.start += start;
        self.length = length;
        self
    }

    /// The bytes of the slots of a type with `width` bytes for each value.
    fn slots(&self, width: usize) -> &'a [u8] {
        let Stored::Bytes(bytes) = self.record.values else {
            return &[];
        };
        // The reader has checked the product for the whole array.
        let start = self.start * width;
        bytes
            .get(start..start + self.length * width)
            .unwrap_or_default()
    }

    fn fixed<T: Element>(&self) -> Fixed<'a, T> {
        Fixed::new(self.slots(T::WIDTH))
    }

    const fn binary(&self, bounds: Bounds<'a>) -> Binary<'a> {
        Binary {
            bounds,
            start: self.start,
            length: self.length,
            base: self.record.base,
            values: match self.record.values {
                Stored::Bytes(bytes) => bytes,
                Stored::Text(text) => text.as_bytes(),
            },
        }
    }

    const fn text(&self, bounds: Bounds<'a>) -> Text<'a> {
        Text {
            bytes: self.binary(bounds),
            whole: match self.record.values {
                Stored::Bytes(_) => None,
                Stored::Text(text) => Some(text),
            },
        }
    }

    fn lists(&self, bounds: Bounds<'a>) -> Values<'s, 'a> {
        // The schema gives each list type one child.
        self.children(None).next().map_or(Values::Null, |elements| {
            Values::Lists(Lists {
                elements,
                bounds,
                start: self.start,
                length: self.length,
            })
        })
    }

    /// The arrays one level below, in full or cut to a window.
    const fn children(&self, window: Option<(usize, usize)>) -> Columns<'s, 'a> {
        Columns {
            fields: self.below.fields,
            arrays: self.below.arrays,
            window,
        }
    }

    /// The values.
    #[must_use]
    pub fn values(&self) -> Values<'s, 'a> {
        let offsets = |width| Bounds::Offsets(Offsets::new(self.record.offsets, width));
        match self.field.data_type() {
            DataType::Bool => Values::Bool(Bits {
                bytes: match self.record.values {
                    Stored::Bytes(bytes) => bytes,
                    Stored::Text(_) => &[],
                },
                start: self.start,
                length: self.length,
            }),
            DataType::Int8 => Values::I8(self.fixed()),
            DataType::Int16 => Values::I16(self.fixed()),
            DataType::Int32
            | DataType::Date32
            | DataType::Time32(_)
            | DataType::Interval(IntervalUnit::YearMonth)
            | DataType::Decimal { bits: 32, .. } => Values::I32(self.fixed()),
            DataType::Int64
            | DataType::Date64
            | DataType::Time64(_)
            | DataType::Timestamp { .. }
            | DataType::Duration(_)
            | DataType::Decimal { bits: 64, .. } => Values::I64(self.fixed()),
            DataType::Decimal { bits: 128, .. } => Values::I128(self.fixed()),
            DataType::Decimal { .. } => Values::FixedBinary(self.binary(Bounds::Size(32))),
            DataType::UInt8 => Values::U8(self.fixed()),
            DataType::UInt16 => Values::U16(self.fixed()),
            DataType::UInt32 => Values::U32(self.fixed()),
            DataType::UInt64 => Values::U64(self.fixed()),
            DataType::Float16 => Values::F16(self.fixed()),
            DataType::Float32 => Values::F32(self.fixed()),
            DataType::Float64 => Values::F64(self.fixed()),
            DataType::Interval(IntervalUnit::DayTime) => Values::DayTime(self.fixed()),
            DataType::Interval(IntervalUnit::MonthDayNano) => Values::MonthDayNano(self.fixed()),
            DataType::FixedSizeBinary { width } => {
                Values::FixedBinary(self.binary(Bounds::Size(width)))
            }
            DataType::Binary => Values::Binary(self.binary(offsets(4))),
            DataType::LargeBinary => Values::Binary(self.binary(offsets(8))),
            DataType::Utf8 => Values::Text(self.text(offsets(4))),
            DataType::LargeUtf8 => Values::Text(self.text(offsets(8))),
            DataType::List | DataType::Map { .. } => self.lists(offsets(4)),
            DataType::LargeList => self.lists(offsets(8)),
            DataType::FixedSizeList { length } => self.lists(Bounds::Size(length)),
            DataType::Struct => Values::Struct(self.children(Some((self.start, self.length)))),
            // The reader refuses a batch with one of the last six types.
            DataType::Null
            | DataType::BinaryView
            | DataType::Utf8View
            | DataType::ListView
            | DataType::LargeListView
            | DataType::Union { .. }
            | DataType::RunEndEncoded => Values::Null,
        }
    }
}

/// The arrays of one level, in the order of the schema.
#[derive(Clone, Debug)]
pub struct Columns<'s, 'a> {
    pub(crate) fields: &'s [FieldRecord<'a>],
    pub(crate) arrays: &'s [ArrayRecord<'a>],
    /// The first slot and the number of slots, where they are not those of the array.
    pub(crate) window: Option<(usize, usize)>,
}

impl<'s, 'a> Iterator for Columns<'s, 'a> {
    type Item = Array<'s, 'a>;

    fn next(&mut self) -> Option<Self::Item> {
        let mut fields = crate::schema::Fields { rest: self.fields };
        let field = fields.next()?;
        let below = self.fields.len() - fields.rest.len() - 1;
        let (record, rest) = self.arrays.split_first()?;
        let (arrays, rest) = rest.split_at_checked(below)?;
        let (start, length) = self.window.unwrap_or((0, record.length));
        let array = Array {
            field,
            record,
            below: Below {
                fields: self.fields.get(1..=below)?,
                arrays,
            },
            start,
            length,
        };
        self.fields = fields.rest;
        self.arrays = rest;
        Some(array)
    }
}

impl FusedIterator for Columns<'_, '_> {}
