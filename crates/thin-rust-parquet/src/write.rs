// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The writer of a file: its row groups and then its footer.

use alloc::vec::Vec;
use core::mem;

use crate::column::Event;
use crate::encode::{BINARY, Held, INTEGER, Output, STRUCT, Thrift, hybrid};
use crate::error::ParquetError;
use crate::limits::{LimitKind, MAX_DEPTH, wide};
use crate::schema::{Logical, Physical, TimeUnit, allowed};

const MAGIC: &[u8] = b"PAR1";
const PLAIN: i32 = 0;
const RLE: i32 = 3;

/// The limits of one write. The caller states each one, and there are no defaults.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WriteLimits {
    /// The bytes of the file. The vector of the caller grows by a quarter of its capacity
    /// at a time, or by more where one step needs it, and never by more than this limit
    /// still allows.
    pub output_bytes: u64,
    /// The bytes that the writer reserves beside the output: a record for every field and
    /// column chunk, and the levels and values of the columns that it is writing. A buffer
    /// that grows counts together with its replacement.
    pub memory_bytes: usize,
    /// The levels of nested fields, as in [`Limits::depth`](crate::Limits::depth).
    pub depth: usize,
    /// The fields of the schema at every level.
    pub fields: usize,
    /// The rows of all row groups. The total cannot pass `i64::MAX`, the most that the
    /// format holds.
    pub rows: u64,
    /// The slots of all columns, with one for each null and each empty list. The total
    /// cannot pass `i64::MAX`.
    pub cells: u64,
    /// The bytes of names, metadata and UTF-8 columns.
    pub text_bytes: u64,
    /// The steps of the writer: one for each field, metadata entry, column chunk and part
    /// of a column, and for each byte of a UTF-8 column.
    pub work: u64,
}

/// One field of a schema to write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FieldSpec<'a> {
    /// The name. The item of a list has the name `element`, the key of a map `key` and its
    /// value `value`.
    pub name: &'a str,
    /// Whether a value can be null. The writer refuses a null where it cannot.
    pub nullable: bool,
    /// The type of the values, with the fields below this one.
    pub data_type: TypeSpec<'a>,
}

/// The type of a field to write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TypeSpec<'a> {
    /// A column of values.
    Primitive {
        /// How the values are stored.
        physical: Physical,
        /// What the values mean, where the file says more than their storage does.
        logical: Option<Logical>,
    },
    /// Lists of one field.
    List(&'a FieldSpec<'a>),
    /// Maps, as lists of entries.
    Map {
        /// The key of an entry, which cannot be null.
        key: &'a FieldSpec<'a>,
        /// The value of an entry. A map without one is a set of keys.
        value: Option<&'a FieldSpec<'a>>,
    },
    /// A group of one field or more.
    Struct(&'a [FieldSpec<'a>]),
}

impl<'a> FieldSpec<'a> {
    /// A column that can be null.
    #[must_use]
    pub const fn new(name: &'a str, physical: Physical, logical: Option<Logical>) -> Self {
        Self {
            name,
            nullable: true,
            data_type: TypeSpec::Primitive { physical, logical },
        }
    }

    /// A field that can be null, of a type with fields below it.
    #[must_use]
    pub const fn nested(name: &'a str, data_type: TypeSpec<'a>) -> Self {
        Self {
            name,
            nullable: true,
            data_type,
        }
    }

    /// The field without nulls.
    #[must_use]
    pub const fn required(mut self) -> Self {
        self.nullable = false;
        self
    }
}

/// One field on the path from the schema to a column.
#[derive(Clone, Copy, Debug, Default)]
struct Step {
    /// The definition level from which the field is not null.
    present: u16,
    nullable: bool,
    list: bool,
}

/// What the writer needs to write one column.
#[derive(Clone, Copy, Debug)]
struct Plan {
    /// The place of the path among the steps of all columns.
    first: usize,
    length: usize,
    /// The fields that the path shares with that of the column before.
    shared: usize,
    physical: Physical,
    logical: Option<Logical>,
    /// The definition level of a value that is present.
    definition: u16,
    /// The repetition level of the innermost list.
    repetition: u16,
}

/// Where a column chunk lies in the file.
#[derive(Clone, Copy, Debug)]
struct Chunk {
    offset: u64,
    size: u64,
    slots: u64,
}

/// What a write has used of its limits. A refused call gives back what it used.
#[derive(Clone, Copy, Debug)]
struct Used {
    bytes: u64,
    rows: u64,
    cells: u64,
    text: u64,
    work: u64,
    chunks: usize,
    groups: usize,
}

/// Adds `amount` to a total, and refuses a total beyond its limit.
#[inline]
fn add(
    used: &mut u64,
    amount: u64,
    limit: u64,
    kind: LimitKind,
    offset: usize,
) -> Result<(), ParquetError> {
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

/// The slots of one column, as their repetition and definition levels.
type Levels = Vec<(u16, u16)>;

/// The buffers and records of a writer.
#[derive(Debug)]
struct State {
    limits: WriteLimits,
    used: Used,
    held: Held,
    steps: Vec<Step>,
    plans: Vec<Plan>,
    chunks: Vec<Chunk>,
    /// The rows of each row group.
    groups: Vec<u64>,
    /// The levels of the column that is written and of the one before it.
    levels: Levels,
    previous: Levels,
    /// The values of the column that is written.
    values: Vec<u8>,
    /// The coded levels of the column that is written.
    coded: Vec<u8>,
}

/// A writer of one file into the vector of the caller.
///
/// [`ParquetWriter::new`] starts the file, each [`ParquetWriter::row_group`] appends one
/// row group and [`ParquetWriter::finish`] appends the footer. The pages are data pages of
/// version 1 with `PLAIN` values, not compressed. The same schema, metadata and values give
/// the same bytes.
///
/// ```
/// use thin_rust_parquet::{
///     Event, FieldSpec, ParquetError, ParquetWriter, Physical, WriteLimits,
/// };
///
/// fn numbers(limits: WriteLimits) -> Result<Vec<u8>, ParquetError> {
///     let fields = [FieldSpec::new("n", Physical::Int64, None)];
///     let mut file = Vec::new();
///     let mut writer = ParquetWriter::new(&fields, &[], limits, &mut file)?;
///     writer.row_group(&mut file, 2, |group| {
///         group.column([Event::Int64(7), Event::Null { depth: 0 }])
///     })?;
///     writer.finish(&mut file)?;
///     Ok(file)
/// }
/// ```
#[derive(Debug)]
pub struct ParquetWriter<'a> {
    fields: &'a [FieldSpec<'a>],
    metadata: &'a [(&'a str, Option<&'a str>)],
    state: State,
}

impl<'a> ParquetWriter<'a> {
    /// Starts a file of the columns of `fields`, whose footer will hold `metadata`.
    ///
    /// # Errors
    ///
    /// [`ParquetError::InvalidType`] where a field has a type that the format does not
    /// allow, [`ParquetError::WrongName`] where the format fixes another name for it, and
    /// [`ParquetError::Limit`] where the schema or the metadata exceed a limit. The vector
    /// then is as it was.
    pub fn new(
        fields: &'a [FieldSpec<'a>],
        metadata: &'a [(&'a str, Option<&'a str>)],
        limits: WriteLimits,
        output: &mut Vec<u8>,
    ) -> Result<Self, ParquetError> {
        let most = i64::MAX.cast_unsigned();
        let limits = WriteLimits {
            rows: limits.rows.min(most),
            cells: limits.cells.min(most),
            ..limits
        };
        let mut state = State {
            limits,
            used: Used {
                bytes: 0,
                rows: 0,
                cells: 0,
                text: 0,
                work: 0,
                chunks: 0,
                groups: 0,
            },
            held: Held {
                bytes: 0,
                limit: limits.memory_bytes,
            },
            steps: Vec::new(),
            plans: Vec::new(),
            chunks: Vec::new(),
            groups: Vec::new(),
            levels: Vec::new(),
            previous: Vec::new(),
            values: Vec::new(),
            coded: Vec::new(),
        };
        let mut walk = Walk {
            path: [Step::default(); MAX_DEPTH],
            shared: 0,
            fields: 0,
        };
        if fields.is_empty() {
            return Err(ParquetError::InvalidType { field: 0 });
        }
        for field in fields {
            state.field(&mut walk, field, 0, 0, 0)?;
        }
        for (key, value) in metadata {
            state.work(1, 0)?;
            state.text(key.len(), 0)?;
            state.text(value.map_or(0, str::len), 0)?;
        }
        let mut out = Output::new(output, 0, state.limits.output_bytes);
        out.append(MAGIC)?;
        state.used.bytes = out.position();
        Ok(Self {
            fields,
            metadata,
            state,
        })
    }

    /// Appends one row group of `rows` rows, whose columns `fill` writes in their order.
    ///
    /// `fill` can stop the row group with an error of its own. The vector then is as it was
    /// before the call, and the writer can go on with another row group. A panic in `fill`
    /// leaves a part of the row group in the vector, and the file then cannot go on.
    ///
    /// # Errors
    ///
    /// The error of `fill`, or [`ParquetError`] when a column does not fit its field or the
    /// other columns, when a column is absent or when the row group exceeds a limit. A
    /// refusal of a column stands even where `fill` ignores it.
    pub fn row_group<E: From<ParquetError>>(
        &mut self,
        output: &mut Vec<u8>,
        rows: usize,
        fill: impl FnOnce(&mut RowGroupWriter<'_, '_>) -> Result<(), E>,
    ) -> Result<(), E> {
        let start = output.len();
        let before = self.state.used;
        let result = self.group(output, rows, fill);
        if result.is_err() {
            output.truncate(start);
            self.state.used = before;
            self.state.chunks.truncate(before.chunks);
            self.state.groups.truncate(before.groups);
        }
        // The next row group then needs the same memory after any outcome of this one.
        self.state.release();
        result
    }

    fn group<E: From<ParquetError>>(
        &mut self,
        output: &mut Vec<u8>,
        rows: usize,
        fill: impl FnOnce(&mut RowGroupWriter<'_, '_>) -> Result<(), E>,
    ) -> Result<(), E> {
        let state = &mut self.state;
        let out = Output::new(output, state.used.bytes, state.limits.output_bytes);
        let limit = state.limits.rows;
        add(
            &mut state.used.rows,
            wide(rows),
            limit,
            LimitKind::Rows,
            out.offset(),
        )?;
        // Every row group needs these records, so a refused one can leave them reserved.
        let columns = state.plans.len();
        state.held.grow(&mut state.chunks, columns, out.offset())?;
        state.held.grow(&mut state.groups, 1, out.offset())?;
        let mut group = RowGroupWriter {
            state,
            out,
            rows: wide(rows),
            next: 0,
            refused: None,
        };
        fill(&mut group)?;
        if let Some(error) = group.refused {
            return Err(error.into());
        }
        let (next, out) = (group.next, group.out);
        if next < self.state.plans.len() {
            return Err(ParquetError::MissingColumn { column: next }.into());
        }
        let state = &mut self.state;
        state
            .held
            .push(&mut state.groups, wide(rows), out.offset())?;
        state.used.groups += 1;
        state.used.bytes = out.position();
        Ok(())
    }

    /// Appends the footer, which ends the file.
    ///
    /// # Errors
    ///
    /// [`ParquetError::Limit`] where the footer would pass the limit of the output. The
    /// vector then is as it was before the call, without a footer.
    pub fn finish(mut self, output: &mut Vec<u8>) -> Result<(), ParquetError> {
        let start = output.len();
        let result = self.footer(output);
        if result.is_err() {
            output.truncate(start);
        }
        result
    }

    fn footer(&mut self, output: &mut Vec<u8>) -> Result<(), ParquetError> {
        let state = &mut self.state;
        let mut out = Output::new(output, state.used.bytes, state.limits.output_bytes);
        let begin = out.position();
        let fields = self.fields;
        let metadata = self.metadata;
        let mut file = Thrift::new(&mut out);
        file.element(|file| {
            file.int32(1, 1)?;
            file.list(2, STRUCT, 1 + fields.iter().map(elements).sum::<usize>())?;
            file.element(|root| {
                root.string(4, "schema")?;
                root.int32(5, count(fields.len()))
            })?;
            for field in fields {
                schema(file, field, None)?;
            }
            let rows: u64 = state.groups.iter().sum();
            file.int64(3, rows.cast_signed())?;
            file.list(4, STRUCT, state.groups.len())?;
            let mut chunks = state.chunks.iter();
            for &rows in &state.groups {
                file.element(|group| {
                    group.list(1, STRUCT, state.plans.len())?;
                    let mut size = 0;
                    let mut names = [""; 2 * MAX_DEPTH];
                    let mut plans = state.plans.iter();
                    for field in fields {
                        columns(field, &mut names, 0, &mut |names| {
                            let (Some(plan), Some(chunk)) = (plans.next(), chunks.next()) else {
                                return Ok(());
                            };
                            size += chunk.size;
                            column_chunk(group, plan, chunk, names)
                        })?;
                    }
                    group.int64(2, size.cast_signed())?;
                    group.int64(3, rows.cast_signed())
                })?;
            }
            if !metadata.is_empty() {
                file.list(5, STRUCT, metadata.len())?;
                for &(key, value) in metadata {
                    file.element(|pair| {
                        pair.string(1, key)?;
                        match value {
                            Some(value) => pair.string(2, value),
                            None => Ok(()),
                        }
                    })?;
                }
            }
            Ok(())
        })?;
        let length = footer_length(out.position() - begin, out.offset())?;
        out.append(&length.to_le_bytes())?;
        out.append(MAGIC)
    }
}

/// A count that a limit or the memory of the machine has bounded.
fn count(value: usize) -> i32 {
    i32::try_from(value).unwrap_or(i32::MAX)
}

/// The elements of the schema that a field takes.
fn elements(field: &FieldSpec<'_>) -> usize {
    match field.data_type {
        TypeSpec::Primitive { .. } => 1,
        TypeSpec::List(item) => 2 + elements(item),
        TypeSpec::Map { key, value } => 2 + elements(key) + value.map_or(0, elements),
        TypeSpec::Struct(fields) => 1 + fields.iter().map(elements).sum::<usize>(),
    }
}

/// The names on the path to a column. A list or a map has two, and its own depth bounds it.
type Names<'a> = [&'a str; 2 * MAX_DEPTH];

/// Calls `leaf` for each column below a field, with the names on its path, of which
/// `length` lie above the field.
fn columns<'a>(
    field: &FieldSpec<'a>,
    names: &mut Names<'a>,
    length: usize,
    leaf: &mut impl FnMut(&[&str]) -> Result<(), ParquetError>,
) -> Result<(), ParquetError> {
    // The schema was walked when the writer was made, so the names are within its depth.
    let mut name = |at: usize, name| {
        if let Some(place) = names.get_mut(at) {
            *place = name;
        }
    };
    name(length, field.name);
    let (one, two) = (length + 1, length + 2);
    match field.data_type {
        TypeSpec::Primitive { .. } => leaf(names.get(..one).unwrap_or_default()),
        TypeSpec::List(item) => {
            name(one, "list");
            columns(item, names, two, leaf)
        }
        TypeSpec::Map { key, value } => {
            name(one, "key_value");
            columns(key, names, two, leaf)?;
            value.map_or(Ok(()), |value| columns(value, names, two, leaf))
        }
        TypeSpec::Struct(fields) => fields
            .iter()
            .try_for_each(|field| columns(field, names, one, leaf)),
    }
}

fn column_chunk(
    group: &mut Thrift<'_, '_>,
    plan: &Plan,
    chunk: &Chunk,
    names: &[&str],
) -> Result<(), ParquetError> {
    group.element(|column| {
        // The metadata is not repeated outside the footer.
        column.int64(2, 0)?;
        column.structure(3, |data| {
            data.int32(1, plan.physical.number())?;
            data.list(2, INTEGER, 2)?;
            data.element_int32(PLAIN)?;
            data.element_int32(RLE)?;
            data.list(3, BINARY, names.len())?;
            for name in names {
                data.element_string(name)?;
            }
            data.int32(4, 0)?;
            data.int64(5, chunk.slots.cast_signed())?;
            data.int64(6, chunk.size.cast_signed())?;
            data.int64(7, chunk.size.cast_signed())?;
            data.int64(9, chunk.offset.cast_signed())
        })
    })
}

/// The repetition type of a field in the schema.
fn repetition(field: &FieldSpec<'_>) -> i32 {
    i32::from(field.nullable)
}

/// Writes the elements of a field. The repeated element of a list or a map is written with
/// it, and `repeated` states the repetition of a field that has another one.
fn schema(
    file: &mut Thrift<'_, '_>,
    field: &FieldSpec<'_>,
    repeated: Option<i32>,
) -> Result<(), ParquetError> {
    let outer = repeated.unwrap_or_else(|| repetition(field));
    let group =
        |file: &mut Thrift<'_, '_>, repetition, name, children, annotation: Option<(i32, i16)>| {
            file.element(|element| {
                element.int32(3, repetition)?;
                element.string(4, name)?;
                element.int32(5, count(children))?;
                let Some((converted, member)) = annotation else {
                    return Ok(());
                };
                element.int32(6, converted)?;
                element.structure(10, |logical| logical.structure(member, |_| Ok(())))
            })
        };
    match field.data_type {
        TypeSpec::Primitive { physical, logical } => file.element(|element| {
            element.int32(1, physical.number())?;
            if let Physical::FixedLenByteArray { width } = physical {
                element.int32(2, count(width))?;
            }
            element.int32(3, outer)?;
            element.string(4, field.name)?;
            let Some(logical) = logical else {
                return Ok(());
            };
            if let Some(converted) = converted(logical) {
                element.int32(6, converted)?;
            }
            if let Logical::Decimal { precision, scale } = logical {
                element.int32(7, scale.cast_signed())?;
                element.int32(8, precision.cast_signed())?;
            }
            match logical {
                // The format has this meaning only as an older annotation.
                Logical::Interval => Ok(()),
                _ => element.structure(10, |union| logical_type(union, logical)),
            }
        }),
        TypeSpec::List(item) => {
            group(file, outer, field.name, 1, Some((3, 3)))?;
            group(file, 2, "list", 1, None)?;
            schema(file, item, None)
        }
        TypeSpec::Map { key, value } => {
            group(file, outer, field.name, 1, Some((1, 2)))?;
            group(file, 2, "key_value", 1 + usize::from(value.is_some()), None)?;
            schema(file, key, None)?;
            value.map_or(Ok(()), |value| schema(file, value, None))
        }
        TypeSpec::Struct(fields) => {
            group(file, outer, field.name, fields.len(), None)?;
            fields
                .iter()
                .try_for_each(|field| schema(file, field, None))
        }
    }
}

/// The older annotation of a logical type, where the format has one. Local times and
/// timestamps carry it as well.
const fn converted(logical: Logical) -> Option<i32> {
    use TimeUnit::{Microsecond, Millisecond, Nanosecond};
    Some(match logical {
        Logical::String => 0,
        Logical::Enum => 4,
        Logical::Decimal { .. } => 5,
        Logical::Date => 6,
        Logical::Time { unit, .. } => match unit {
            Millisecond => 7,
            Microsecond => 8,
            Nanosecond => return None,
        },
        Logical::Timestamp { unit, .. } => match unit {
            Millisecond => 9,
            Microsecond => 10,
            Nanosecond => return None,
        },
        Logical::Integer { bits, signed } => {
            let base = if signed { 15 } else { 11 };
            base + match bits {
                8 => 0,
                16 => 1,
                32 => 2,
                _ => 3,
            }
        }
        Logical::Json => 19,
        Logical::Bson => 20,
        Logical::Interval => 21,
        Logical::Uuid | Logical::Float16 | Logical::Unknown => return None,
    })
}

/// Writes the one member of the union of a logical type.
fn logical_type(union: &mut Thrift<'_, '_>, logical: Logical) -> Result<(), ParquetError> {
    let time = |member: &mut Thrift<'_, '_>, unit, utc| {
        member.boolean(1, utc)?;
        let unit = match unit {
            TimeUnit::Millisecond => 1,
            TimeUnit::Microsecond => 2,
            TimeUnit::Nanosecond => 3,
        };
        member.structure(2, |units| units.structure(unit, |_| Ok(())))
    };
    let empty = |union: &mut Thrift<'_, '_>, id| union.structure(id, |_| Ok(()));
    match logical {
        Logical::String => empty(union, 1),
        Logical::Enum => empty(union, 4),
        Logical::Decimal { precision, scale } => union.structure(5, |member| {
            member.int32(1, scale.cast_signed())?;
            member.int32(2, precision.cast_signed())
        }),
        Logical::Date => empty(union, 6),
        Logical::Time { unit, utc } => union.structure(7, |member| time(member, unit, utc)),
        Logical::Timestamp { unit, utc } => union.structure(8, |member| time(member, unit, utc)),
        Logical::Integer { bits, signed } => union.structure(10, |member| {
            member.int8(1, bits)?;
            member.boolean(2, signed)
        }),
        Logical::Unknown => empty(union, 11),
        Logical::Json => empty(union, 12),
        Logical::Bson => empty(union, 13),
        Logical::Uuid => empty(union, 14),
        Logical::Float16 => empty(union, 15),
        Logical::Interval => Ok(()),
    }
}

/// The walk of the schema that plans the columns.
struct Walk {
    path: [Step; MAX_DEPTH],
    /// The fields that the next column shares with the one before.
    shared: usize,
    fields: usize,
}

impl State {
    /// Drops the buffers of the columns, so that a smaller row group has their room.
    fn release(&mut self) {
        self.held.release(&mut self.levels);
        self.held.release(&mut self.previous);
        self.held.release(&mut self.values);
        self.held.release(&mut self.coded);
    }

    #[inline]
    fn work(&mut self, amount: u64, offset: usize) -> Result<(), ParquetError> {
        let limit = self.limits.work;
        add(&mut self.used.work, amount, limit, LimitKind::Work, offset)
    }

    fn text(&mut self, bytes: usize, offset: usize) -> Result<(), ParquetError> {
        let limit = self.limits.text_bytes;
        let kind = LimitKind::Text;
        add(&mut self.used.text, wide(bytes), limit, kind, offset)
    }

    /// Plans the columns of a field, which lies `depth` fields below the schema and has
    /// `definition` and `repetition` levels above it.
    fn field(
        &mut self,
        walk: &mut Walk,
        field: &FieldSpec<'_>,
        depth: usize,
        definition: u16,
        repetition: u16,
    ) -> Result<(), ParquetError> {
        let limit = self.limits.depth.min(MAX_DEPTH);
        if depth >= limit {
            return Err(ParquetError::Limit {
                kind: LimitKind::Depth,
                limit: wide(limit),
                offset: 0,
            });
        }
        let index = walk.fields;
        walk.fields += 1;
        if walk.fields > self.limits.fields {
            return Err(ParquetError::Limit {
                kind: LimitKind::Fields,
                limit: wide(self.limits.fields),
                offset: 0,
            });
        }
        self.work(1, 0)?;
        self.text(field.name.len(), 0)?;
        let invalid = ParquetError::InvalidType { field: index };
        let definition = definition + u16::from(field.nullable);
        let list = matches!(field.data_type, TypeSpec::List(_) | TypeSpec::Map { .. });
        if let Some(step) = walk.path.get_mut(depth) {
            *step = Step {
                present: definition,
                nullable: field.nullable,
                list,
            };
        }
        let below = depth + 1;
        match field.data_type {
            TypeSpec::Primitive { physical, logical } => {
                let plan = Plan {
                    first: self.steps.len(),
                    length: below,
                    shared: walk.shared,
                    physical,
                    logical,
                    definition,
                    repetition,
                };
                self.plan(walk, plan, index)?;
            }
            TypeSpec::List(item) => {
                named(item, "element", walk.fields)?;
                self.field(walk, item, below, definition + 1, repetition + 1)?;
            }
            TypeSpec::Map { key, value } => {
                named(key, "key", walk.fields)?;
                if key.nullable {
                    return Err(ParquetError::InvalidType { field: walk.fields });
                }
                self.field(walk, key, below, definition + 1, repetition + 1)?;
                if let Some(value) = value {
                    named(value, "value", walk.fields)?;
                    self.field(walk, value, below, definition + 1, repetition + 1)?;
                }
            }
            TypeSpec::Struct(fields) => {
                if fields.is_empty() {
                    return Err(invalid);
                }
                for field in fields {
                    self.field(walk, field, below, definition, repetition)?;
                }
            }
        }
        walk.shared = walk.shared.min(depth);
        Ok(())
    }

    /// Notes the column of a field of values, which is the field `index` of the schema.
    fn plan(&mut self, walk: &mut Walk, plan: Plan, index: usize) -> Result<(), ParquetError> {
        let invalid = ParquetError::InvalidType { field: index };
        if let Physical::FixedLenByteArray { width } = plan.physical
            && (width == 0 || i32::try_from(width).is_err())
        {
            return Err(invalid);
        }
        if let Some(logical) = plan.logical {
            allowed(logical, plan.physical, index)?;
            let stated = match logical {
                Logical::Integer { bits, .. } => matches!(bits, 8 | 16 | 32 | 64),
                // The format states the precision in 31 bits, and the scale is not above it.
                Logical::Decimal { precision, .. } => i32::try_from(precision).is_ok(),
                _ => true,
            };
            if !stated {
                return Err(invalid);
            }
        }
        self.held.grow(&mut self.steps, plan.length, 0)?;
        self.steps
            .extend_from_slice(walk.path.get(..plan.length).unwrap_or_default());
        self.held.push(&mut self.plans, plan, 0)?;
        walk.shared = plan.length;
        Ok(())
    }

    /// Whether the levels of the column agree with those of the column before on the fields
    /// that both have: the lengths of their lists and where they are null.
    fn agrees(&self, plan: &Plan) -> bool {
        let shared = self
            .steps
            .get(plan.first..plan.first + plan.shared)
            .unwrap_or_default();
        let Some(last) = shared.last() else {
            return true;
        };
        let definition = last.present + u16::from(last.list);
        let repetition = shared.iter().filter(|step| step.list).count();
        let seen = |at: bool| {
            let levels = if at { &self.previous } else { &self.levels };
            levels
                .iter()
                .copied()
                .filter(move |&(level, _)| usize::from(level) <= repetition)
                .map(move |(level, present)| (level, present.min(definition)))
        };
        seen(true).eq(seen(false))
    }
}

/// Refuses a field whose name is not the one that the format fixes for it.
fn named(field: &FieldSpec<'_>, name: &'static str, index: usize) -> Result<(), ParquetError> {
    if field.name == name {
        Ok(())
    } else {
        Err(ParquetError::WrongName { field: index, name })
    }
}

/// A list of a column whose end is not yet given.
#[derive(Clone, Copy, Debug, Default)]
struct List {
    /// The step of the list on the path.
    step: usize,
    /// The repetition level of its first item.
    first: u16,
    items: bool,
}

/// Where the parts of one column are within its rows.
struct Parts {
    lists: [List; MAX_DEPTH],
    /// The open lists.
    open: usize,
    rows: u64,
    booleans: usize,
}

impl Parts {
    /// The innermost open list.
    fn innermost(&self) -> Option<List> {
        let at = self.open.checked_sub(1)?;
        self.lists.get(at).copied()
    }

    /// Notes that a row or an item of the innermost open list is complete.
    fn complete(&mut self) {
        match self
            .open
            .checked_sub(1)
            .and_then(|at| self.lists.get_mut(at))
        {
            Some(list) => list.items = true,
            None => self.rows += 1,
        }
    }

    /// Takes one part of the column of `plan`, which is a field of the schema itself and holds
    /// no lists.
    #[inline]
    fn take_flat(
        &mut self,
        state: &mut State,
        plan: &Plan,
        event: Event<'_>,
        wrong: ParquetError,
        offset: usize,
    ) -> Result<(), ParquetError> {
        let definition = match event {
            Event::Null { depth: 0 } if plan.definition > 0 => {
                cell(state, offset)?;
                0
            }
            Event::Null { .. } | Event::Open | Event::Close => return Err(wrong),
            _ => {
                cell(state, offset)?;
                plain(state, plan, event, &mut self.booleans, wrong, offset)?;
                plan.definition
            }
        };
        self.rows += 1;
        slot(state, (0, definition), offset)
    }

    /// Takes one part of the column of `plan`.
    fn take(
        &mut self,
        state: &mut State,
        plan: &Plan,
        event: Event<'_>,
        wrong: ParquetError,
        offset: usize,
    ) -> Result<(), ParquetError> {
        let path = state
            .steps
            .get(plan.first..plan.first + plan.length)
            .unwrap_or_default();
        let innermost = self.innermost();
        // The field at which the part starts, and the repetition level of its slot.
        let (start, level) = match innermost {
            None => (0, 0),
            Some(list) if list.items => {
                (list.step + 1, u16::try_from(self.open).map_err(|_| wrong)?)
            }
            Some(list) => (list.step + 1, list.first),
        };
        // A part may pass groups, which then are present, and never a list.
        let passes = |end: usize| {
            path.get(start..end)
                .is_some_and(|steps| steps.iter().all(|step| !step.list))
        };
        let definition = match event {
            Event::Open => {
                let step = path
                    .iter()
                    .enumerate()
                    .skip(start)
                    .find(|(_, step)| step.list)
                    .map(|(at, _)| at)
                    .ok_or(wrong)?;
                *self.lists.get_mut(self.open).ok_or(wrong)? = List {
                    step,
                    first: level,
                    items: false,
                };
                self.open += 1;
                return Ok(());
            }
            Event::Close => {
                let list = innermost.ok_or(wrong)?;
                let present = path.get(list.step).ok_or(wrong)?.present;
                self.open -= 1;
                // An empty list is a slot of its own.
                if !list.items {
                    cell(state, offset)?;
                    slot(state, (list.first, present), offset)?;
                }
                self.complete();
                return Ok(());
            }
            Event::Null { depth } => {
                let step = path
                    .get(depth)
                    .filter(|step| step.nullable && passes(depth))
                    .ok_or(wrong)?
                    .present;
                cell(state, offset)?;
                step - 1
            }
            _ => {
                if !passes(path.len()) {
                    return Err(wrong);
                }
                // The slot is admitted before its value is copied.
                cell(state, offset)?;
                plain(state, plan, event, &mut self.booleans, wrong, offset)?;
                plan.definition
            }
        };
        slot(state, (level, definition), offset)?;
        self.complete();
        Ok(())
    }
}

/// Writes the columns of one row group, in their order.
///
/// After a refusal, each later call gives the same refusal.
#[expect(
    missing_debug_implementations,
    reason = "the value exists only inside the call that writes a row group"
)]
pub struct RowGroupWriter<'w, 'o> {
    state: &'w mut State,
    out: Output<'o>,
    rows: u64,
    /// The next column.
    next: usize,
    refused: Option<ParquetError>,
}

impl RowGroupWriter<'_, '_> {
    /// Writes the next column from its parts, which are those that
    /// [`ParquetFile::column`](crate::ParquetFile::column) gives: one value, one null or
    /// one list from [`Event::Open`] to [`Event::Close`] for each row. A column of the
    /// `STRING`, `ENUM` or `JSON` type takes [`Event::Text`], and another column of byte
    /// strings takes [`Event::Bytes`]. Each column of a list or a group states the same
    /// lengths and nulls of it. The writer does not check that a value is in the range
    /// that its logical type states.
    ///
    /// # Errors
    ///
    /// [`ParquetError`] when the parts do not fit the next column, its rows or the column
    /// before it, or exceed a limit, and [`ParquetError::NoColumn`] when the schema has no
    /// further column.
    pub fn column<'v>(
        &mut self,
        events: impl IntoIterator<Item = Event<'v>>,
    ) -> Result<(), ParquetError> {
        if let Some(error) = self.refused {
            return Err(error);
        }
        let result = self.write(events);
        if let Err(error) = result {
            self.refused = Some(error);
        }
        result
    }

    fn write<'v>(
        &mut self,
        events: impl IntoIterator<Item = Event<'v>>,
    ) -> Result<(), ParquetError> {
        let column = self.next;
        let plan = *self.state.plans.get(column).ok_or(ParquetError::NoColumn {
            group: self.state.used.groups,
            column,
        })?;
        self.state.work(1, self.out.offset())?;
        self.collect(&plan, column, events)?;
        if !self.state.agrees(&plan) {
            return Err(ParquetError::InconsistentColumn { column });
        }
        self.page(&plan)?;
        mem::swap(&mut self.state.levels, &mut self.state.previous);
        self.next += 1;
        Ok(())
    }

    /// Takes the parts of a column into its levels and values.
    fn collect<'v>(
        &mut self,
        plan: &Plan,
        column: usize,
        events: impl IntoIterator<Item = Event<'v>>,
    ) -> Result<(), ParquetError> {
        let offset = self.out.offset();
        let state = &mut *self.state;
        state.levels.clear();
        state.values.clear();
        let mut parts = Parts {
            lists: [List::default(); MAX_DEPTH],
            open: 0,
            rows: 0,
            booleans: 0,
        };
        // A column with lists has a step for the list and one for its value.
        let flat = plan.length == 1;
        let mut count = 0_usize;
        for event in events {
            let wrong = ParquetError::WrongValue {
                column,
                event: count,
            };
            count += 1;
            state.work(1, offset)?;
            if flat {
                parts.take_flat(state, plan, event, wrong, offset)?;
            } else {
                parts.take(state, plan, event, wrong, offset)?;
            }
        }
        if parts.open != 0 {
            return Err(ParquetError::WrongValue {
                column,
                event: count,
            });
        }
        if parts.rows != self.rows {
            return Err(ParquetError::WrongRows {
                column,
                rows: parts.rows,
            });
        }
        Ok(())
    }

    /// Appends the column chunk of the levels and values that are collected, as one page.
    fn page(&mut self, plan: &Plan) -> Result<(), ParquetError> {
        let state = &mut *self.state;
        let out = &mut self.out;
        let start = out.position();
        let offset = out.offset();
        state.coded.clear();
        let mut sections = [0, 0];
        let [repetition, definition] = &mut sections;
        if plan.repetition > 0 {
            section(state, plan.repetition, true, offset)?;
            *repetition = state.coded.len();
        }
        if plan.definition > 0 {
            section(state, plan.definition, false, offset)?;
        }
        *definition = state.coded.len();
        let coded = (state.coded.len(), state.values.len());
        let (size, slots) = stated(coded, state.levels.len(), offset)?;
        let mut header = Thrift::new(out);
        header.element(|page| {
            page.int32(1, 0)?;
            page.int32(2, size)?;
            page.int32(3, size)?;
            page.structure(5, |data| {
                data.int32(1, slots)?;
                data.int32(2, PLAIN)?;
                data.int32(3, RLE)?;
                data.int32(4, RLE)
            })
        })?;
        out.append(&state.coded)?;
        out.append(&state.values)?;
        let chunk = Chunk {
            offset: start,
            size: out.position() - start,
            slots: wide(state.levels.len()),
        };
        state.held.push(&mut state.chunks, chunk, offset)?;
        state.used.chunks += 1;
        Ok(())
    }
}

/// The size and the slots of a page of `coded` bytes of levels and of values, which the
/// format states in 31 bits.
fn stated(coded: (usize, usize), slots: usize, offset: usize) -> Result<(i32, i32), ParquetError> {
    let most = ParquetError::Limit {
        kind: LimitKind::Output,
        limit: 0x7fff_ffff,
        offset,
    };
    let size = coded.0.checked_add(coded.1).ok_or(most)?;
    match (i32::try_from(size), i32::try_from(slots)) {
        (Ok(size), Ok(slots)) => Ok((size, slots)),
        _ => Err(most),
    }
}

/// The length of the footer, which the file states in 32 bits.
fn footer_length(bytes: u64, offset: usize) -> Result<u32, ParquetError> {
    u32::try_from(bytes).map_err(|_| ParquetError::Limit {
        kind: LimitKind::Output,
        limit: u64::from(u32::MAX),
        offset,
    })
}

/// Counts one slot of a column.
#[inline]
fn cell(state: &mut State, offset: usize) -> Result<(), ParquetError> {
    let limit = state.limits.cells;
    add(&mut state.used.cells, 1, limit, LimitKind::Cells, offset)
}

/// Notes the levels of a slot that is counted.
#[inline]
fn slot(state: &mut State, levels: (u16, u16), offset: usize) -> Result<(), ParquetError> {
    state.held.push(&mut state.levels, levels, offset)
}

/// Appends a section of levels up to `most`, after its length.
fn section(
    state: &mut State,
    most: u16,
    repetition: bool,
    offset: usize,
) -> Result<(), ParquetError> {
    let at = state.coded.len();
    state.held.grow(&mut state.coded, 4, offset)?;
    state.coded.extend_from_slice(&[0; 4]);
    let levels = state
        .levels
        .iter()
        .map(move |&(first, second)| if repetition { first } else { second });
    hybrid(
        levels,
        most.bit_width(),
        &mut state.held,
        &mut state.coded,
        offset,
    )?;
    // A longer section is refused with its page.
    let length = u32::try_from(state.coded.len() - at - 4).unwrap_or(u32::MAX);
    if let Some(place) = state.coded.get_mut(at..at + 4) {
        place.copy_from_slice(&length.to_le_bytes());
    }
    Ok(())
}

/// Appends one value in the `PLAIN` form of the column, or refuses it.
#[inline]
fn plain(
    state: &mut State,
    plan: &Plan,
    event: Event<'_>,
    booleans: &mut usize,
    wrong: ParquetError,
    offset: usize,
) -> Result<(), ParquetError> {
    let text = matches!(
        plan.logical,
        Some(Logical::String | Logical::Enum | Logical::Json)
    );
    // A column of this type is always null.
    if plan.logical == Some(Logical::Unknown) {
        return Err(wrong);
    }
    let mut prefix = None;
    let number;
    let bytes: &[u8] = match (plan.physical, event) {
        (Physical::Boolean, Event::Boolean(value)) => {
            if booleans.is_multiple_of(8) {
                state.held.push(&mut state.values, 0, offset)?;
            }
            if let Some(byte) = state.values.last_mut() {
                *byte |= u8::from(value) << (*booleans % 8);
            }
            *booleans += 1;
            return Ok(());
        }
        (Physical::Int32, Event::Int32(value)) => {
            number = widen(value.to_le_bytes());
            number.get(..4).unwrap_or_default()
        }
        (Physical::Float, Event::Float(value)) => {
            number = widen(value.to_le_bytes());
            number.get(..4).unwrap_or_default()
        }
        (Physical::Int64, Event::Int64(value)) => {
            number = value.to_le_bytes();
            &number
        }
        (Physical::Double, Event::Double(value)) => {
            number = value.to_le_bytes();
            &number
        }
        (Physical::Int96, Event::Int96(ref value)) => {
            state.held.grow(&mut state.values, value.len(), offset)?;
            state.values.extend_from_slice(value);
            return Ok(());
        }
        (Physical::ByteArray, Event::Text(value)) if text => {
            state.text(value.len(), offset)?;
            state.work(wide(value.len()), offset)?;
            prefix = Some(value.len());
            value.as_bytes()
        }
        (Physical::ByteArray, Event::Bytes(value)) if !text => {
            prefix = Some(value.len());
            value
        }
        (Physical::FixedLenByteArray { width }, Event::Bytes(value)) if value.len() == width => {
            value
        }
        _ => return Err(wrong),
    };
    if let Some(length) = prefix {
        state.held.grow(&mut state.values, 4, offset)?;
        // A longer value is refused with its page.
        let length = u32::try_from(length).unwrap_or(u32::MAX);
        state.values.extend_from_slice(&length.to_le_bytes());
    }
    state.held.grow(&mut state.values, bytes.len(), offset)?;
    state.values.extend_from_slice(bytes);
    Ok(())
}

/// Four bytes in the place of eight.
fn widen(bytes: [u8; 4]) -> [u8; 8] {
    let mut wide = [0; 8];
    for (to, from) in wide.iter_mut().zip(bytes) {
        *to = from;
    }
    wide
}

#[cfg(test)]
mod tests {
    use super::{footer_length, stated};
    use crate::{LimitKind, ParquetError};

    /// No test of a whole file holds a page or a footer of this size.
    #[test]
    fn a_page_or_a_footer_beyond_what_the_file_states_is_refused() {
        let refused = |limit| ParquetError::Limit {
            kind: LimitKind::Output,
            limit,
            offset: 9,
        };
        let most = 0x7fff_ffff;
        assert_eq!(stated((most - 3, 3), most, 9), Ok((i32::MAX, i32::MAX)));
        for (coded, slots) in [((most - 3, 4), 1), ((0, 1), most + 1), ((usize::MAX, 1), 1)] {
            assert_eq!(stated(coded, slots, 9), Err(refused(0x7fff_ffff)));
        }
        let bound = u64::from(u32::MAX);
        assert_eq!(footer_length(bound, 9), Ok(u32::MAX));
        assert_eq!(footer_length(bound + 1, 9), Err(refused(bound)));
    }
}
