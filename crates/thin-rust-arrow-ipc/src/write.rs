// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The writer of a stream: its schema, then its batches, then the marker that ends it.

use alloc::vec::Vec;

use crate::error::ArrowError;
use crate::limits::{Meter, WriteLimits, wide};
use crate::output::Output;
use crate::schema::{DataType, IntervalUnit, TimeUnit, decimal_digits, reserve};
use crate::values::{Element, ElementKind};

/// One field of a schema to write, with the fields below it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FieldSpec<'a> {
    /// The name.
    pub name: &'a str,
    /// The type of the values.
    pub data_type: DataType<'a>,
    /// Whether a value can be null. The writer refuses a null where it cannot.
    pub nullable: bool,
    /// The key and value pairs of the field. A value can be any bytes, but some readers
    /// refuse one that is not UTF-8.
    pub metadata: &'a [(&'a str, &'a [u8])],
    /// The fields one level below: the element of a list, the members of a struct, or the
    /// entries of a map.
    pub children: &'a [FieldSpec<'a>],
}

impl<'a> FieldSpec<'a> {
    /// A field that can be null, without metadata or children.
    #[must_use]
    pub const fn new(name: &'a str, data_type: DataType<'a>) -> Self {
        Self {
            name,
            data_type,
            nullable: true,
            metadata: &[],
            children: &[],
        }
    }

    /// The field with these fields one level below it.
    #[must_use]
    pub const fn with_children(mut self, children: &'a [Self]) -> Self {
        self.children = children;
        self
    }

    /// The field without nulls.
    #[must_use]
    pub const fn required(mut self) -> Self {
        self.nullable = false;
        self
    }

    /// Whether the format allows the parameters and the children.
    fn is_valid(&self) -> bool {
        let fits = |size| i32::try_from(size).is_ok();
        let parameters = match self.data_type {
            DataType::Decimal {
                bits, precision, ..
            } => decimal_digits(i32::from(bits))
                .is_some_and(|(_, digits)| (1..=digits).contains(&precision)),
            DataType::Time32(unit) => matches!(unit, TimeUnit::Second | TimeUnit::Millisecond),
            DataType::Time64(unit) => matches!(unit, TimeUnit::Microsecond | TimeUnit::Nanosecond),
            DataType::FixedSizeBinary { width } => fits(width),
            DataType::FixedSizeList { length } => fits(length),
            DataType::Map { .. } => self.children.first().is_some_and(|entries| {
                entries.data_type == DataType::Struct
                    && !entries.nullable
                    && matches!(entries.children, [key, _] if !key.nullable)
            }),
            _ => true,
        };
        parameters && self.data_type.takes_children(self.children.len())
    }
}

/// How the slots of an array are stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Layout {
    Null,
    Bool,
    Fixed(ElementKind),
    Bytes { width: usize },
    Variable { wide: bool, text: bool },
    Lists { wide: bool },
    FixedLists { length: usize },
    Struct,
}

impl Layout {
    const fn buffers(self) -> usize {
        match self {
            Self::Null => 0,
            Self::Struct | Self::FixedLists { .. } => 1,
            Self::Bool | Self::Fixed(_) | Self::Bytes { .. } | Self::Lists { .. } => 2,
            Self::Variable { .. } => 3,
        }
    }
}

/// A parameter of a type: the bytes that it occupies, or zero where it is absent, and its
/// value.
type Parameter = (u8, i32);
const ABSENT: Parameter = (0, 0);

const fn unit(unit: TimeUnit) -> Parameter {
    let number = match unit {
        TimeUnit::Second => 0,
        TimeUnit::Millisecond => 1,
        TimeUnit::Microsecond => 2,
        TimeUnit::Nanosecond => 3,
    };
    (2, number)
}

/// The layout of a type, its number in the union `Type`, and its parameters by slot. None
/// for a type that the writer does not write.
fn form(data_type: &DataType<'_>) -> Option<(Layout, u8, [Parameter; 3])> {
    use ElementKind as Kind;
    let integer = |kind, bits, signed: bool| {
        let parameters = [(4, bits), (1, i32::from(signed)), ABSENT];
        (Layout::Fixed(kind), 2, parameters)
    };
    let one = |layout, number, parameter| (layout, number, [parameter, ABSENT, ABSENT]);
    let plain = |layout, number| one(layout, number, ABSENT);
    let variable = |wide, text, number| plain(Layout::Variable { wide, text }, number);
    // `FieldSpec::is_valid` has refused a size beyond 31 bits.
    let size = |size: usize| (4, i32::try_from(size).unwrap_or(i32::MAX));
    Some(match *data_type {
        DataType::Null => plain(Layout::Null, 1),
        DataType::Int8 => integer(Kind::I8, 8, true),
        DataType::Int16 => integer(Kind::I16, 16, true),
        DataType::Int32 => integer(Kind::I32, 32, true),
        DataType::Int64 => integer(Kind::I64, 64, true),
        DataType::UInt8 => integer(Kind::U8, 8, false),
        DataType::UInt16 => integer(Kind::U16, 16, false),
        DataType::UInt32 => integer(Kind::U32, 32, false),
        DataType::UInt64 => integer(Kind::U64, 64, false),
        DataType::Float16 => one(Layout::Fixed(Kind::U16), 3, (2, 0)),
        DataType::Float32 => one(Layout::Fixed(Kind::F32), 3, (2, 1)),
        DataType::Float64 => one(Layout::Fixed(Kind::F64), 3, (2, 2)),
        DataType::Binary => variable(false, false, 4),
        DataType::Utf8 => variable(false, true, 5),
        DataType::Bool => plain(Layout::Bool, 6),
        DataType::Decimal {
            bits,
            precision,
            scale,
        } => {
            let layout = match bits {
                32 => Layout::Fixed(Kind::I32),
                64 => Layout::Fixed(Kind::I64),
                128 => Layout::Fixed(Kind::I128),
                _ => Layout::Bytes { width: 32 },
            };
            let precision = i32::from(precision);
            (
                layout,
                7,
                [(4, precision), (4, scale), (4, i32::from(bits))],
            )
        }
        DataType::Date32 => one(Layout::Fixed(Kind::I32), 8, (2, 0)),
        DataType::Date64 => one(Layout::Fixed(Kind::I64), 8, (2, 1)),
        DataType::Time32(of) => (Layout::Fixed(Kind::I32), 9, [unit(of), (4, 32), ABSENT]),
        DataType::Time64(of) => (Layout::Fixed(Kind::I64), 9, [unit(of), (4, 64), ABSENT]),
        DataType::Timestamp { unit: of, timezone } => {
            // The second parameter refers to the zone.
            let zone = timezone.filter(|zone| !zone.is_empty());
            let zone = zone.map_or(ABSENT, |_| (4, 0));
            (Layout::Fixed(Kind::I64), 10, [unit(of), zone, ABSENT])
        }
        DataType::Interval(IntervalUnit::YearMonth) => one(Layout::Fixed(Kind::I32), 11, (2, 0)),
        DataType::Interval(IntervalUnit::DayTime) => one(Layout::Fixed(Kind::DayTime), 11, (2, 1)),
        DataType::Interval(IntervalUnit::MonthDayNano) => {
            one(Layout::Fixed(Kind::MonthDayNano), 11, (2, 2))
        }
        DataType::List => plain(Layout::Lists { wide: false }, 12),
        DataType::Struct => plain(Layout::Struct, 13),
        DataType::FixedSizeBinary { width } => one(Layout::Bytes { width }, 15, size(width)),
        DataType::FixedSizeList { length } => one(Layout::FixedLists { length }, 16, size(length)),
        DataType::Map { keys_sorted } => {
            let sorted = (1, i32::from(keys_sorted));
            one(Layout::Lists { wide: false }, 17, sorted)
        }
        DataType::Duration(of) => one(Layout::Fixed(Kind::I64), 18, unit(of)),
        DataType::LargeBinary => variable(true, false, 19),
        DataType::LargeUtf8 => variable(true, true, 20),
        DataType::LargeList => plain(Layout::Lists { wide: true }, 21),
        DataType::BinaryView
        | DataType::Utf8View
        | DataType::ListView
        | DataType::LargeListView
        | DataType::Union { .. }
        | DataType::RunEndEncoded => return None,
    })
}

/// What the writer keeps of one field. The list has each field before its children.
#[derive(Clone, Copy, Debug)]
struct Plan {
    layout: Layout,
    nullable: bool,
    /// The number of records after this one that are below it.
    below: usize,
    /// The slots of the array in the current batch.
    slots: usize,
}

/// Writes a stream into a vector of the caller, one record batch at a time.
///
/// Each call appends to the vector that it is given. The caller can take the bytes away
/// between two calls, so the memory of a long stream is that of its largest batch. A call
/// that is refused leaves the vector and the totals of the limits as they were.
///
/// The same schema and values always give the same bytes.
///
/// ```
/// use thin_rust_arrow_ipc::{ArrowError, DataType, FieldSpec, StreamWriter, WriteLimits};
///
/// fn write(rows: &[(i64, Option<&str>)], limits: WriteLimits) -> Result<Vec<u8>, ArrowError> {
///     let fields = [
///         FieldSpec::new("id", DataType::Int64).required(),
///         FieldSpec::new("name", DataType::Utf8),
///     ];
///     let mut stream = Vec::new();
///     let mut writer = StreamWriter::new(&fields, &[], limits, &mut stream)?;
///     for rows in rows.chunks(10_000) {
///         writer.batch(&mut stream, rows.len(), |batch| {
///             batch.fixed(rows.iter().map(|row| Some(row.0)))?;
///             batch.texts(rows.iter().map(|row| row.1))
///         })?;
///     }
///     writer.finish(&mut stream)?;
///     Ok(stream)
/// }
/// ```
#[derive(Debug)]
pub struct StreamWriter {
    meter: Meter,
    plans: Vec<Plan>,
    /// The buffers of one batch.
    buffers: usize,
    /// The bytes of the stream so far.
    written: usize,
}

impl StreamWriter {
    /// Appends the schema, as one message.
    ///
    /// The message alone is the form that [`read_schema`](crate::read_schema) reads, for
    /// a schema that is stored in other metadata.
    ///
    /// # Errors
    ///
    /// [`ArrowError`] when a field has a type that the format does not allow or that the
    /// writer does not write, or when the schema exceeds a limit.
    pub fn new(
        fields: &[FieldSpec<'_>],
        metadata: &[(&str, &[u8])],
        limits: WriteLimits,
        output: &mut Vec<u8>,
    ) -> Result<Self, ArrowError> {
        let start = output.len();
        let mut writer = Self {
            meter: Meter::for_writer(limits),
            plans: Vec::new(),
            buffers: 0,
            written: 0,
        };
        let result = writer.schema(fields, metadata, output);
        if let Err(error) = result {
            output.truncate(start);
            return Err(error);
        }
        writer.written = output.len() - start;
        Ok(writer)
    }

    fn schema(
        &mut self,
        fields: &[FieldSpec<'_>],
        metadata: &[(&str, &[u8])],
        output: &mut Vec<u8>,
    ) -> Result<(), ArrowError> {
        let mut count = 0;
        count_specs(fields, 1, &mut count, &mut self.meter)?;
        let limit = self.meter.limits.memory_bytes;
        reserve(&mut self.plans, count, 0, limit, 0)?;
        let mut output = Output::new(output, 0, &mut self.meter);
        let [header, _] = message(&mut output, 1)?;
        // The byte order is little-endian, which is the zero that the table has.
        let [_, columns, pairs] =
            output.table(header, [2, 4, if metadata.is_empty() { 0 } else { 4 }])?;
        write_fields(&mut output, columns, fields, &mut self.plans)?;
        write_pairs(&mut output, pairs, metadata)?;
        output.end_metadata()?;
        self.buffers = self.plans.iter().map(|plan| plan.layout.buffers()).sum();
        Ok(())
    }

    /// Appends one batch, whose arrays `fill` writes in the order of the schema, each
    /// field before its children.
    ///
    /// `fill` can stop the batch with an error of its own. The vector then is as it was
    /// before the call, and the writer can go on with another batch. A panic in `fill`
    /// leaves a part of the batch in the vector, and the stream then cannot go on.
    ///
    /// # Errors
    ///
    /// The error of `fill`, or [`ArrowError`] when an array does not fit its field, when
    /// an array is absent or when the batch exceeds a limit. A refusal of an array stands
    /// even where `fill` ignores it.
    pub fn batch<E: From<ArrowError>>(
        &mut self,
        output: &mut Vec<u8>,
        rows: usize,
        fill: impl FnOnce(&mut BatchWriter<'_>) -> Result<(), E>,
    ) -> Result<(), E> {
        let start = output.len();
        let before = self.meter;
        let result = self.write_batch(output, rows, fill);
        if result.is_err() {
            output.truncate(start);
            self.meter = before;
        } else {
            self.written = self.written.saturating_add(output.len() - start);
        }
        result
    }

    fn write_batch<E: From<ArrowError>>(
        &mut self,
        output: &mut Vec<u8>,
        rows: usize,
        fill: impl FnOnce(&mut BatchWriter<'_>) -> Result<(), E>,
    ) -> Result<(), E> {
        self.meter.rows(rows, self.written)?;
        let mut field = 0;
        while let Some(plan) = self.plans.get_mut(field) {
            plan.slots = rows;
            field += 1 + plan.below;
        }
        let mut output = Output::new(output, self.written, &mut self.meter);
        let [header, body_length] = message(&mut output, 3)?;
        let [length, nodes, buffers] = output.table(header, [8, 4, 4])?;
        output.put(length, wide(rows).to_le_bytes());
        let node = output.vector(nodes, self.plans.len(), 16)?;
        let buffer = output.vector(buffers, self.buffers, 16)?;
        let body = output.end_metadata()?;
        let mut batch = BatchWriter {
            output,
            plans: &mut self.plans,
            next: 0,
            node,
            buffer,
            body,
            refused: None,
        };
        fill(&mut batch)?;
        if let Some(error) = batch.refused {
            return Err(error.into());
        }
        if batch.next < batch.plans.len() {
            return Err(ArrowError::MissingArray { field: batch.next }.into());
        }
        let length = batch.output.position() - body;
        batch.output.put(body_length, wide(length).to_le_bytes());
        Ok(())
    }

    /// Appends the marker that ends the stream.
    ///
    /// # Errors
    ///
    /// [`ArrowError`] when the eight bytes of the marker exceed the limit of the output.
    pub fn finish(mut self, output: &mut Vec<u8>) -> Result<(), ArrowError> {
        let marker = [0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0];
        Output::new(output, self.written, &mut self.meter).append(&marker)
    }
}

/// Starts a message, and gives the positions of the reference to its header and of the
/// length of its body.
fn message(output: &mut Output<'_>, kind: u8) -> Result<[usize; 2], ArrowError> {
    let root = output.frame()?;
    let [version, header_kind, header, body_length] = output.table(root, [2, 1, 4, 8])?;
    // Metadata version V5.
    output.put(version, 4_i16.to_le_bytes());
    output.put(header_kind, [kind]);
    Ok([header, body_length])
}

/// Counts the fields at every level, and applies the limits to them.
fn count_specs(
    fields: &[FieldSpec<'_>],
    depth: usize,
    count: &mut usize,
    meter: &mut Meter,
) -> Result<(), ArrowError> {
    for field in fields {
        meter.depth(depth, 0)?;
        meter.field(0)?;
        *count += 1;
        count_specs(field.children, depth + 1, count, meter)?;
    }
    Ok(())
}

/// Appends the vector of the fields of one level, and everything below them.
/// [`count_specs`] has bounded the recursion.
fn write_fields(
    output: &mut Output<'_>,
    from: usize,
    fields: &[FieldSpec<'_>],
    plans: &mut Vec<Plan>,
) -> Result<(), ArrowError> {
    let references = output.vector(from, fields.len(), 4)?;
    for (index, spec) in fields.iter().enumerate() {
        let field = plans.len();
        if !spec.is_valid() {
            return Err(ArrowError::InvalidType { field });
        }
        let (layout, kind, parameters) =
            form(&spec.data_type).ok_or(ArrowError::UnsupportedType { field })?;
        plans.push(Plan {
            layout,
            nullable: spec.nullable,
            below: 0,
            slots: 0,
        });
        let pairs = if spec.metadata.is_empty() { 0 } else { 4 };
        // The dictionary in slot 4 is absent.
        let [name, nullable, type_kind, type_table, _, children, metadata] =
            output.table(references + 4 * index, [4, 1, 1, 4, 0, 4, pairs])?;
        output.put(nullable, [u8::from(spec.nullable)]);
        output.put(type_kind, [kind]);
        output.string(name, spec.name.as_bytes())?;
        let slots = output.table(type_table, parameters.map(|(width, _)| width))?;
        for (at, (width, value)) in slots.into_iter().zip(parameters) {
            let [first, second, ..] = value.to_le_bytes();
            match width {
                0 => {}
                1 => output.put(at, [first]),
                2 => output.put(at, [first, second]),
                _ => output.put(at, value.to_le_bytes()),
            }
        }
        if let DataType::Timestamp {
            timezone: Some(zone),
            ..
        } = spec.data_type
            && !zone.is_empty()
        {
            output.string(slots[1], zone.as_bytes())?;
        }
        write_pairs(output, metadata, spec.metadata)?;
        write_fields(output, children, spec.children, plans)?;
        let below = plans.len() - field - 1;
        if let Some(plan) = plans.get_mut(field) {
            plan.below = below;
        }
    }
    Ok(())
}

/// Appends the key and value pairs of a schema or a field, if there are any.
fn write_pairs(
    output: &mut Output<'_>,
    from: usize,
    pairs: &[(&str, &[u8])],
) -> Result<(), ArrowError> {
    if pairs.is_empty() {
        return Ok(());
    }
    output.meter.work(pairs.len(), output.offset())?;
    let references = output.vector(from, pairs.len(), 4)?;
    for (index, (key, value)) in pairs.iter().enumerate() {
        let [key_at, value_at] = output.table(references + 4 * index, [4, 4])?;
        output.string(key_at, key.as_bytes())?;
        output.string(value_at, value)?;
    }
    Ok(())
}

/// Writes the arrays of one batch, in the order of the schema, each field before its
/// children.
///
/// Each method writes the next array and takes one item for each of its slots, which is
/// `None` for a null. A column has as many slots as the batch has rows. The members of a
/// struct have as many as the struct, also where the struct is null. The elements of all
/// lists of an array follow one another as one array.
///
/// After a refusal, each later call gives the same refusal.
#[expect(
    missing_debug_implementations,
    reason = "the value exists only inside the call that writes a batch"
)]
pub struct BatchWriter<'w> {
    output: Output<'w>,
    plans: &'w mut [Plan],
    /// The field of the next array.
    next: usize,
    /// The position of the description of the next array.
    node: usize,
    /// The position of the description of the next buffer.
    buffer: usize,
    /// The position of the body.
    body: usize,
    refused: Option<ArrowError>,
}

impl BatchWriter<'_> {
    /// Writes the values of an integer, a floating-point number, a date, a time, a
    /// timestamp, a duration, an interval or a decimal of up to 128 bits.
    ///
    /// The Rust type has to be the one that [`Values`](crate::Values) gives for the
    /// field: `i64` for a timestamp, `i128` for a decimal of 128 bits, and `u16` with the
    /// bits of a `Float16`. The writer does not check that a value is in the range that
    /// the type of the field states, such as the digits of a decimal.
    ///
    /// # Errors
    ///
    /// [`ArrowError`] when the values do not fit the next field or exceed a limit.
    pub fn fixed<T: Element>(
        &mut self,
        values: impl IntoIterator<Item = Option<T>>,
    ) -> Result<(), ArrowError> {
        self.array(|batch, field, plan| {
            if plan.layout != Layout::Fixed(T::KIND) {
                return Err(ArrowError::WrongValues { field });
            }
            let validity = batch.validity(plan)?;
            let at = batch.zone(plan.slots.checked_mul(T::WIDTH))?;
            batch.slots(field, plan, validity, values, |output, slot, value| {
                if let Some(value) = value {
                    value.write(output.written(at + slot * T::WIDTH));
                }
                Ok(())
            })
        })
    }

    /// Writes truth values.
    ///
    /// # Errors
    ///
    /// [`ArrowError`] when the values do not fit the next field or exceed a limit.
    pub fn bools(
        &mut self,
        values: impl IntoIterator<Item = Option<bool>>,
    ) -> Result<(), ArrowError> {
        self.array(|batch, field, plan| {
            if plan.layout != Layout::Bool {
                return Err(ArrowError::WrongValues { field });
            }
            let validity = batch.validity(plan)?;
            let at = batch.zone(Some(plan.slots.div_ceil(8)))?;
            batch.slots(field, plan, validity, values, |output, slot, value| {
                if value == Some(true) {
                    mark(output, at, slot);
                }
                Ok(())
            })
        })
    }

    /// Writes texts.
    ///
    /// # Errors
    ///
    /// [`ArrowError`] when the values do not fit the next field or exceed a limit, or
    /// when 32-bit offsets cannot hold their total length.
    pub fn texts<T: AsRef<str>>(
        &mut self,
        values: impl IntoIterator<Item = Option<T>>,
    ) -> Result<(), ArrowError> {
        self.array(|batch, field, plan| {
            let Layout::Variable { wide, text: true } = plan.layout else {
                return Err(ArrowError::WrongValues { field });
            };
            batch.variable(field, plan, wide, values, |output, value| {
                let bytes = value.as_ref().as_bytes();
                output.meter.text(bytes.len(), output.offset())?;
                output.meter.work(bytes.len(), output.offset())?;
                output.append(bytes)
            })
        })
    }

    /// Writes byte strings, for `Binary`, `LargeBinary`, `FixedSizeBinary` and, as 32
    /// bytes in little-endian order, for decimals of 256 bits.
    ///
    /// # Errors
    ///
    /// [`ArrowError`] when the values do not fit the next field or exceed a limit, when
    /// one does not have the width of the field, or when 32-bit offsets cannot hold their
    /// total length.
    pub fn bytes<T: AsRef<[u8]>>(
        &mut self,
        values: impl IntoIterator<Item = Option<T>>,
    ) -> Result<(), ArrowError> {
        self.array(|batch, field, plan| match plan.layout {
            Layout::Variable { wide, text: false } => {
                batch.variable(field, plan, wide, values, |output, value| {
                    output.append(value.as_ref())
                })
            }
            Layout::Bytes { width } => {
                let validity = batch.validity(plan)?;
                let at = batch.zone(plan.slots.checked_mul(width))?;
                batch.slots(field, plan, validity, values, |output, slot, value| {
                    let Some(value) = value else {
                        return Ok(());
                    };
                    let value = value.as_ref();
                    check_length(field, slot, width, value.len())?;
                    if let Some(place) = output.written(at + slot * width).get_mut(..width) {
                        place.copy_from_slice(value);
                    }
                    Ok(())
                })
            }
            _ => Err(ArrowError::WrongValues { field }),
        })
    }

    /// Writes the number of elements of each list, for `List`, `LargeList`,
    /// `FixedSizeList` and `Map`. The next array has the elements of all lists.
    ///
    /// A null list has no elements. In a `FixedSizeList` every list has the elements that
    /// the type states, also a null one, whose elements have no meaning.
    ///
    /// # Errors
    ///
    /// [`ArrowError`] when the lists do not fit the next field or exceed a limit, or when
    /// the offsets of the type cannot hold the total number of elements.
    pub fn lists(
        &mut self,
        lengths: impl IntoIterator<Item = Option<usize>>,
    ) -> Result<(), ArrowError> {
        self.array(|batch, field, plan| {
            let elements;
            let nulls = match plan.layout {
                Layout::Lists { wide } => {
                    let validity = batch.validity(plan)?;
                    let at = batch.offsets(plan, wide)?;
                    let mut end = 0;
                    let nulls =
                        batch.slots(field, plan, validity, lengths, |output, slot, length| {
                            let length = length.unwrap_or(0);
                            put_offset(output, at, slot, wide, &mut end, length)
                                .ok_or(ArrowError::OffsetRange { field, slot })
                        })?;
                    elements = Some(end);
                    nulls
                }
                Layout::FixedLists { length: size } => {
                    let validity = batch.validity(plan)?;
                    elements = plan.slots.checked_mul(size);
                    batch.slots(field, plan, validity, lengths, |_, slot, length| {
                        check_length(field, slot, size, length.unwrap_or(size))
                    })?
                }
                _ => return Err(ArrowError::WrongValues { field }),
            };
            let slots = elements.ok_or(ArrowError::OffsetRange { field, slot: 0 })?;
            if let Some(child) = batch.plans.get_mut(field + 1) {
                child.slots = slots;
            }
            Ok(nulls)
        })
    }

    /// Writes whether each struct has a value. The next arrays are its members.
    ///
    /// # Errors
    ///
    /// [`ArrowError`] when the structs do not fit the next field or exceed a limit.
    pub fn structs(&mut self, valid: impl IntoIterator<Item = bool>) -> Result<(), ArrowError> {
        self.array(|batch, field, plan| {
            if plan.layout != Layout::Struct {
                return Err(ArrowError::WrongValues { field });
            }
            let validity = batch.validity(plan)?;
            let valid = valid.into_iter().map(|valid| valid.then_some(()));
            let nulls = batch.slots(field, plan, validity, valid, |_, _, _| Ok(()))?;
            let mut child = field + 1;
            while child <= field + plan.below {
                let Some(member) = batch.plans.get_mut(child) else {
                    break;
                };
                member.slots = plan.slots;
                child += 1 + member.below;
            }
            Ok(nulls)
        })
    }

    /// Writes an array of the type `Null`, which has no values.
    ///
    /// # Errors
    ///
    /// [`ArrowError`] when the next field has another type or a limit is exceeded.
    pub fn nulls(&mut self) -> Result<(), ArrowError> {
        self.array(|_, field, plan| {
            if plan.layout != Layout::Null {
                return Err(ArrowError::WrongValues { field });
            }
            if !plan.nullable && plan.slots != 0 {
                return Err(ArrowError::NullSlot { field, slot: 0 });
            }
            Ok(plan.slots)
        })
    }

    /// Writes the next array with `write`, which gives its number of nulls, and then
    /// describes it.
    fn array(
        &mut self,
        write: impl FnOnce(&mut Self, usize, Plan) -> Result<usize, ArrowError>,
    ) -> Result<(), ArrowError> {
        if let Some(error) = self.refused {
            return Err(error);
        }
        let field = self.next;
        let result = match self.plans.get(field).copied() {
            Some(plan) => self.describe(plan).and_then(|()| write(self, field, plan)),
            None => Err(ArrowError::ExtraArray { fields: field }),
        };
        match result {
            Ok(nulls) => {
                self.output.put(self.node + 8, wide(nulls).to_le_bytes());
                self.node += 16;
                self.next += 1;
                Ok(())
            }
            Err(error) => {
                self.refused = Some(error);
                Err(error)
            }
        }
    }

    /// Applies the limits to an array, and writes its number of slots.
    fn describe(&mut self, plan: Plan) -> Result<(), ArrowError> {
        let offset = self.output.offset();
        self.output.meter.work(1 + plan.layout.buffers(), offset)?;
        self.output.meter.cells(plan.slots, offset)?;
        self.output.put(self.node, wide(plan.slots).to_le_bytes());
        Ok(())
    }

    /// Describes the bytes from `start` as the next buffer, and pads them.
    fn end_buffer(&mut self, start: usize) -> Result<(), ArrowError> {
        let length = self.output.position() - start;
        let from = wide(start - self.body).to_le_bytes();
        self.output.put(self.buffer, from);
        self.output.put(self.buffer + 8, wide(length).to_le_bytes());
        self.buffer += 16;
        self.output.align(8, 0)
    }

    /// Appends the next buffer as zeros, and gives its position.
    fn zone(&mut self, length: Option<usize>) -> Result<usize, ArrowError> {
        let length = length.ok_or(ArrowError::Storage {
            error: thin_rust_allocation::StorageError::SizeOverflow,
        })?;
        let at = self.output.zeros(length)?;
        self.end_buffer(at)?;
        Ok(at)
    }

    /// Appends the validity bitmap, which is empty for a field that cannot be null.
    fn validity(&mut self, plan: Plan) -> Result<usize, ArrowError> {
        self.zone(Some(if plan.nullable {
            plan.slots.div_ceil(8)
        } else {
            0
        }))
    }

    /// Appends the offsets, and gives the position of the one after the first.
    fn offsets(&mut self, plan: Plan, wide: bool) -> Result<usize, ArrowError> {
        let width = if wide { 8 } else { 4 };
        let count = plan.slots.checked_add(1);
        let at = self.zone(count.and_then(|count| count.checked_mul(width)))?;
        Ok(at + width)
    }

    /// Takes one item for each slot, and gives the number of nulls.
    fn slots<T>(
        &mut self,
        field: usize,
        plan: Plan,
        validity: usize,
        values: impl IntoIterator<Item = Option<T>>,
        mut write: impl FnMut(&mut Output<'_>, usize, Option<T>) -> Result<(), ArrowError>,
    ) -> Result<usize, ArrowError> {
        let count = ArrowError::SlotCount {
            field,
            expected: plan.slots,
        };
        let mut values = values.into_iter();
        let mut nulls = 0;
        for slot in 0..plan.slots {
            let value = values.next().ok_or(count)?;
            if value.is_none() {
                if !plan.nullable {
                    return Err(ArrowError::NullSlot { field, slot });
                }
                nulls += 1;
            } else if plan.nullable {
                mark(&mut self.output, validity, slot);
            }
            write(&mut self.output, slot, value)?;
        }
        if values.next().is_some() {
            return Err(count);
        }
        Ok(nulls)
    }

    /// Writes values that differ in length. `append` appends the bytes of one.
    fn variable<T>(
        &mut self,
        field: usize,
        plan: Plan,
        wide: bool,
        values: impl IntoIterator<Item = Option<T>>,
        append: impl Fn(&mut Output<'_>, &T) -> Result<(), ArrowError>,
    ) -> Result<usize, ArrowError> {
        let validity = self.validity(plan)?;
        let at = self.offsets(plan, wide)?;
        let start = self.output.position();
        let mut end = 0;
        let nulls = self.slots(field, plan, validity, values, |output, slot, value| {
            let before = output.position();
            if let Some(value) = &value {
                append(output, value)?;
            }
            let length = output.position() - before;
            put_offset(output, at, slot, wide, &mut end, length)
                .ok_or(ArrowError::OffsetRange { field, slot })
        })?;
        self.end_buffer(start)?;
        Ok(nulls)
    }
}

/// Sets the bit of a slot in the bits at `at`.
fn mark(output: &mut Output<'_>, at: usize, slot: usize) {
    if let Some(byte) = output.written(at + slot / 8).first_mut() {
        *byte |= 1 << (slot % 8);
    }
}

/// Moves `end` by `length` and writes it as the offset after `slot`. None where the
/// offsets cannot hold it.
fn put_offset(
    output: &mut Output<'_>,
    at: usize,
    slot: usize,
    wide: bool,
    end: &mut usize,
    length: usize,
) -> Option<()> {
    *end = end.checked_add(length)?;
    if wide {
        let offset = i64::try_from(*end).ok()?;
        output.put(at + slot * 8, offset.to_le_bytes());
    } else {
        let offset = i32::try_from(*end).ok()?;
        output.put(at + slot * 4, offset.to_le_bytes());
    }
    Some(())
}

const fn check_length(
    field: usize,
    slot: usize,
    expected: usize,
    found: usize,
) -> Result<(), ArrowError> {
    if expected == found {
        return Ok(());
    }
    Err(ArrowError::ValueLength {
        field,
        slot,
        expected,
        found,
    })
}
