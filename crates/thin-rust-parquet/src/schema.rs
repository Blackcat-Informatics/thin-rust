// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The schema of a file: its fields with their types.

use alloc::vec::Vec;
use core::iter::FusedIterator;

use crate::error::ParquetError;
use crate::limits::{Meter, Total, wide};
use crate::thrift::{Decoder, Kind};

/// How the values of a column are stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Physical {
    /// A truth value.
    Boolean,
    /// A 32-bit integer.
    Int32,
    /// A 64-bit integer.
    Int64,
    /// A 96-bit value, which older writers use for timestamps.
    Int96,
    /// A 32-bit floating-point number.
    Float,
    /// A 64-bit floating-point number.
    Double,
    /// Bytes of any length.
    ByteArray,
    /// Bytes of one length for all values.
    FixedLenByteArray {
        /// The length.
        width: usize,
    },
}

impl Physical {
    /// The number of the type in the metadata.
    pub(crate) const fn number(self) -> i32 {
        match self {
            Self::Boolean => 0,
            Self::Int32 => 1,
            Self::Int64 => 2,
            Self::Int96 => 3,
            Self::Float => 4,
            Self::Double => 5,
            Self::ByteArray => 6,
            Self::FixedLenByteArray { .. } => 7,
        }
    }
}

/// The unit of a time or a timestamp.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TimeUnit {
    /// Thousandths of a second.
    Millisecond,
    /// Millionths of a second.
    Microsecond,
    /// Billionths of a second.
    Nanosecond,
}

/// What the stored values of a column mean.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Logical {
    /// UTF-8 text.
    String,
    /// The name of a member of an enumeration, as UTF-8 text.
    Enum,
    /// A JSON document.
    Json,
    /// A BSON document.
    Bson,
    /// A UUID of 16 bytes.
    Uuid,
    /// A 16-bit floating-point number.
    Float16,
    /// Days since 1970-01-01.
    Date,
    /// A time of day.
    Time {
        /// The unit.
        unit: TimeUnit,
        /// Whether the time is adjusted to UTC.
        utc: bool,
    },
    /// A count of units since 1970-01-01.
    Timestamp {
        /// The unit.
        unit: TimeUnit,
        /// Whether the count starts at midnight UTC. Otherwise the zone is not known.
        utc: bool,
    },
    /// An integer of a stated width.
    Integer {
        /// The width: 8, 16, 32 or 64.
        bits: u8,
        /// Whether the integer has a sign.
        signed: bool,
    },
    /// An integer that counts units of a power of ten. Byte strings hold it in two's
    /// complement with the most significant byte first.
    Decimal {
        /// The number of decimal digits.
        precision: u32,
        /// The number of digits after the decimal point.
        scale: u32,
    },
    /// Months, days and milliseconds in 12 bytes.
    Interval,
    /// No value but null.
    Unknown,
}

#[derive(Clone, Copy, Debug)]
enum NodeKind {
    Leaf {
        column: usize,
        physical: Physical,
        logical: Option<Logical>,
    },
    List,
    Map,
    Struct,
}

/// One field of the schema. The fields below it follow it, up to `end`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Node<'a> {
    name: &'a str,
    nullable: bool,
    kind: NodeKind,
    end: usize,
    /// The field that this one is directly below.
    parent: Option<usize>,
}

/// A column of values: a field of the schema that has no fields below it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Column {
    /// The position of its field in the records of the schema.
    pub(crate) node: usize,
    pub(crate) physical: Physical,
    /// The definition level of a value that is present.
    pub(crate) definition: u16,
    /// The repetition level of the innermost list.
    pub(crate) repetition: u16,
}

/// The fields at one level of the schema, in their order.
#[derive(Clone, Debug)]
pub struct Fields<'a> {
    nodes: &'a [Node<'a>],
    next: usize,
    end: usize,
}

impl Node<'_> {
    pub(crate) const fn parent(&self) -> Option<usize> {
        self.parent
    }

    pub(crate) const fn nullable(&self) -> bool {
        self.nullable
    }

    /// Whether the field is a list of the fields below it, as a map is of its entries.
    pub(crate) const fn is_list(&self) -> bool {
        matches!(self.kind, NodeKind::List | NodeKind::Map)
    }

    /// What the values of a column mean.
    pub(crate) const fn logical(&self) -> Option<Logical> {
        match self.kind {
            NodeKind::Leaf { logical, .. } => logical,
            NodeKind::List | NodeKind::Map | NodeKind::Struct => None,
        }
    }
}

impl<'a> Fields<'a> {
    pub(crate) const fn roots(nodes: &'a [Node<'a>]) -> Self {
        Self {
            nodes,
            next: 0,
            end: nodes.len(),
        }
    }
}

impl<'a> Iterator for Fields<'a> {
    type Item = Field<'a>;

    fn next(&mut self) -> Option<Field<'a>> {
        if self.next >= self.end {
            return None;
        }
        let index = self.next;
        self.next = self.nodes.get(index)?.end;
        Some(Field {
            nodes: self.nodes,
            index,
        })
    }
}

impl FusedIterator for Fields<'_> {}

/// One field of the schema.
#[derive(Clone, Copy, Debug)]
pub struct Field<'a> {
    nodes: &'a [Node<'a>],
    index: usize,
}

/// The type of a field.
///
/// The groups by which Parquet stores a list or a map are resolved, by the rules of the
/// format for older writers as well. A repeated field without an annotation is a list of
/// required values of its own name.
#[derive(Clone, Debug)]
pub enum DataType<'a> {
    /// A column of values.
    Primitive {
        /// The position of the column among all columns of the file.
        column: usize,
        /// How the values are stored.
        physical: Physical,
        /// What the values mean, where the file says more than their storage does.
        logical: Option<Logical>,
    },
    /// Lists of one field.
    List(Field<'a>),
    /// Maps, as lists of entries.
    Map {
        /// The key of an entry.
        key: Field<'a>,
        /// The value of an entry. A map without one is a set of keys.
        value: Option<Field<'a>>,
    },
    /// A group of fields.
    Struct(Fields<'a>),
}

impl<'a> Field<'a> {
    fn node(&self) -> Node<'a> {
        self.nodes.get(self.index).copied().unwrap_or(Node {
            name: "",
            nullable: false,
            kind: NodeKind::Struct,
            end: self.index,
            parent: None,
        })
    }

    /// The name of the field.
    #[must_use]
    pub fn name(&self) -> &'a str {
        self.node().name
    }

    /// Whether a value of the field can be null.
    #[must_use]
    pub fn nullable(&self) -> bool {
        self.node().nullable
    }

    /// The type of the field.
    #[must_use]
    pub fn data_type(&self) -> DataType<'a> {
        let node = self.node();
        let mut below = Fields {
            nodes: self.nodes,
            next: self.index + 1,
            end: node.end,
        };
        match node.kind {
            NodeKind::Leaf {
                column,
                physical,
                logical,
            } => DataType::Primitive {
                column,
                physical,
                logical,
            },
            NodeKind::Struct => DataType::Struct(below),
            // A list and a map are built with their fields, so the first one is there.
            NodeKind::List => match below.next() {
                Some(item) => DataType::List(item),
                None => DataType::Struct(below),
            },
            NodeKind::Map => match below.next() {
                Some(key) => DataType::Map {
                    key,
                    value: below.next(),
                },
                None => DataType::Struct(below),
            },
        }
    }
}

/// An annotation of an element, from its logical type or from the older converted type.
#[derive(Clone, Copy, Debug)]
enum Annotation {
    List,
    Map,
    Value(Logical),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Repetition {
    Required,
    Optional,
    Repeated,
}

/// An element of the schema as the footer states it.
#[derive(Clone, Copy, Debug, Default)]
struct Element<'a> {
    physical: Option<i32>,
    width: Option<i32>,
    repetition: Option<i32>,
    name: Option<&'a str>,
    children: Option<i32>,
    converted: Option<i32>,
    scale: Option<i32>,
    precision: Option<i32>,
    logical: Option<Annotation>,
}

/// The schema of a file.
#[derive(Debug)]
pub(crate) struct Schema<'a> {
    pub(crate) nodes: Vec<Node<'a>>,
    pub(crate) columns: Vec<Column>,
}

impl<'a> Schema<'a> {
    /// Reads the list of elements at `decoder`, in a field whose header states `kind`.
    pub(crate) fn read(
        decoder: &mut Decoder<'a>,
        kind: Kind,
        meter: &mut Meter,
    ) -> Result<Self, ParquetError> {
        let count = decoder.list(kind, Kind::Struct, meter)?;
        let offset = decoder.offset();
        let fields = count
            .checked_sub(1)
            .ok_or(ParquetError::MalformedMetadata { offset })?;
        let mut elements = Vec::new();
        meter.charge(Total::Fields, wide(fields), offset)?;
        meter.reserve(&mut elements, count, offset)?;
        for index in 0..count {
            elements.push(read_element(decoder, index, meter)?);
        }
        let mut builder = Builder {
            elements: &elements,
            next: 1,
            offset,
            schema: Self {
                nodes: Vec::new(),
                columns: Vec::new(),
            },
        };
        // A repeated element without an annotation makes a list and its value.
        let records = fields.saturating_mul(2);
        meter.reserve(&mut builder.schema.nodes, records, offset)?;
        meter.reserve(&mut builder.schema.columns, fields, offset)?;
        let root = builder.element(0)?;
        Builder::name(root, 0)?;
        if root.physical.is_some() {
            return Err(ParquetError::InvalidType { field: 0 });
        }
        for _ in 0..Builder::children(root, 0)? {
            builder.field(Levels::default(), meter)?;
        }
        if builder.next != count {
            return Err(ParquetError::MalformedMetadata { offset });
        }
        let schema = builder.schema;
        meter.release(&elements);
        Ok(schema)
    }
}

/// The levels of the part of the schema that is built.
#[derive(Clone, Copy, Debug, Default)]
struct Levels {
    depth: usize,
    definition: u16,
    repetition: u16,
}

impl Levels {
    /// The levels below a field, which is one definition level deeper if it is optional.
    fn below(self, optional: bool) -> Self {
        Self {
            depth: self.depth + 1,
            definition: self.definition + u16::from(optional),
            repetition: self.repetition,
        }
    }

    /// The levels of a repeated group: one more definition and repetition level.
    const fn repeated(self) -> Self {
        Self {
            depth: self.depth,
            definition: self.definition + 1,
            repetition: self.repetition + 1,
        }
    }
}

struct Builder<'a, 'e> {
    elements: &'e [Element<'a>],
    /// The next element to build.
    next: usize,
    offset: usize,
    schema: Schema<'a>,
}

impl<'a> Builder<'a, '_> {
    fn element(&self, index: usize) -> Result<Element<'a>, ParquetError> {
        self.elements
            .get(index)
            .copied()
            .ok_or(ParquetError::MalformedMetadata {
                offset: self.offset,
            })
    }

    /// The number of elements directly below a group.
    fn children(element: Element<'a>, index: usize) -> Result<usize, ParquetError> {
        element
            .children
            .and_then(|count| usize::try_from(count).ok())
            .ok_or(ParquetError::InvalidType { field: index })
    }

    fn name(element: Element<'a>, index: usize) -> Result<&'a str, ParquetError> {
        element
            .name
            .ok_or(ParquetError::InvalidType { field: index })
    }

    fn repetition(element: Element<'a>, index: usize) -> Result<Repetition, ParquetError> {
        match element.repetition {
            Some(0) => Ok(Repetition::Required),
            Some(1) => Ok(Repetition::Optional),
            Some(2) => Ok(Repetition::Repeated),
            _ => Err(ParquetError::InvalidType { field: index }),
        }
    }

    fn push(
        &mut self,
        name: &'a str,
        nullable: bool,
        kind: NodeKind,
        levels: Levels,
        meter: &Meter,
    ) -> Result<usize, ParquetError> {
        meter.depth(levels.depth + 1, self.offset)?;
        let index = self.schema.nodes.len();
        self.schema.nodes.push(Node {
            name,
            nullable,
            kind,
            end: index + 1,
            parent: None,
        });
        Ok(index)
    }

    /// Ends the field at `index` after the fields below it, which are all built.
    fn close(&mut self, index: usize) {
        let end = self.schema.nodes.len();
        let mut below = index + 1;
        while let Some(node) = self.schema.nodes.get_mut(below) {
            node.parent = Some(index);
            below = node.end;
        }
        if let Some(node) = self.schema.nodes.get_mut(index) {
            node.end = end;
        }
    }

    /// Builds the field that starts at the next element.
    fn field(&mut self, levels: Levels, meter: &Meter) -> Result<(), ParquetError> {
        let index = self.next;
        let element = self.element(index)?;
        let repetition = Self::repetition(element, index)?;
        self.next += 1;
        if repetition == Repetition::Repeated {
            // A list or a map is required or optional.
            if let Some(Annotation::List | Annotation::Map) = annotation(element, index)? {
                return Err(ParquetError::InvalidType { field: index });
            }
            let name = Self::name(element, index)?;
            let list = self.push(name, false, NodeKind::List, levels, meter)?;
            let item = levels.repeated().below(false);
            self.value(element, index, false, item, meter)?;
            self.close(list);
            return Ok(());
        }
        let nullable = repetition == Repetition::Optional;
        self.value(element, index, nullable, levels, meter)
    }

    /// Builds the field of `element`, whose elements below start at the next one. The
    /// levels are those above the field.
    fn value(
        &mut self,
        element: Element<'a>,
        index: usize,
        nullable: bool,
        levels: Levels,
        meter: &Meter,
    ) -> Result<(), ParquetError> {
        let name = Self::name(element, index)?;
        let annotation = annotation(element, index)?;
        let below = levels.below(nullable);
        if let Some(number) = element.physical {
            if element.children.is_some_and(|count| count != 0) {
                return Err(ParquetError::InvalidType { field: index });
            }
            let physical = physical(number, element.width, index)?;
            let logical = match annotation {
                None => None,
                Some(Annotation::Value(logical)) => {
                    allowed(logical, physical, index)?;
                    Some(logical)
                }
                Some(Annotation::List | Annotation::Map) => {
                    return Err(ParquetError::InvalidType { field: index });
                }
            };
            let column = self.schema.columns.len();
            let kind = NodeKind::Leaf {
                column,
                physical,
                logical,
            };
            let node = self.push(name, nullable, kind, levels, meter)?;
            self.schema.columns.push(Column {
                node,
                physical,
                definition: below.definition,
                repetition: below.repetition,
            });
            return Ok(());
        }
        let children = Self::children(element, index)?;
        match annotation {
            None => {
                let group = self.push(name, nullable, NodeKind::Struct, levels, meter)?;
                for _ in 0..children {
                    self.field(below, meter)?;
                }
                self.close(group);
            }
            Some(Annotation::List) => {
                let list = self.push(name, nullable, NodeKind::List, levels, meter)?;
                self.items(name, index, children, below, meter)?;
                self.close(list);
            }
            Some(Annotation::Map) => {
                let map = self.push(name, nullable, NodeKind::Map, levels, meter)?;
                self.entries(index, children, below, meter)?;
                self.close(map);
            }
            Some(Annotation::Value(_)) => {
                return Err(ParquetError::InvalidType { field: index });
            }
        }
        Ok(())
    }

    /// The repeated element below a list or a map, which is its only element.
    fn repeated(
        &mut self,
        parent: usize,
        children: usize,
    ) -> Result<(usize, Element<'a>), ParquetError> {
        let index = self.next;
        let element = self.element(index)?;
        if children != 1 || Self::repetition(element, index)? != Repetition::Repeated {
            return Err(ParquetError::InvalidType { field: parent });
        }
        self.next += 1;
        Ok((index, element))
    }

    /// Builds the items of a list by the four rules of the format.
    fn items(
        &mut self,
        list: &str,
        parent: usize,
        children: usize,
        levels: Levels,
        meter: &Meter,
    ) -> Result<(), ParquetError> {
        let (index, element) = self.repeated(parent, children)?;
        let item = levels.repeated();
        let name = Self::name(element, index)?;
        let tuple = name.strip_suffix("_tuple") == Some(list);
        let wrapper = element.physical.is_none()
            && element.children == Some(1)
            && element.converted.is_none()
            && element.logical.is_none()
            && name != "array"
            && !tuple
            && Self::repetition(self.element(self.next)?, self.next)? != Repetition::Repeated;
        // The repeated group of three levels holds the item, which is not repeated itself.
        // Any other repeated element is the item.
        if wrapper {
            return self.field(item, meter);
        }
        self.value(element, index, false, item, meter)
    }

    /// Builds the key and the value of a map.
    fn entries(
        &mut self,
        parent: usize,
        children: usize,
        levels: Levels,
        meter: &Meter,
    ) -> Result<(), ParquetError> {
        let (index, element) = self.repeated(parent, children)?;
        let fields = Self::children(element, index)?;
        if element.physical.is_some() || !(1..=2).contains(&fields) {
            return Err(ParquetError::InvalidType { field: parent });
        }
        for field in 0..fields {
            // A key is required, and a value is not repeated.
            let repetition = Self::repetition(self.element(self.next)?, self.next)?;
            let allowed = match repetition {
                Repetition::Required => true,
                Repetition::Optional => field > 0,
                Repetition::Repeated => false,
            };
            if !allowed {
                return Err(ParquetError::InvalidType { field: self.next });
            }
            self.field(levels.repeated(), meter)?;
        }
        Ok(())
    }
}

fn physical(number: i32, width: Option<i32>, field: usize) -> Result<Physical, ParquetError> {
    Ok(match number {
        0 => Physical::Boolean,
        1 => Physical::Int32,
        2 => Physical::Int64,
        3 => Physical::Int96,
        4 => Physical::Float,
        5 => Physical::Double,
        6 => Physical::ByteArray,
        7 => Physical::FixedLenByteArray {
            width: width
                .and_then(|width| usize::try_from(width).ok())
                .filter(|&width| width > 0)
                .ok_or(ParquetError::InvalidType { field })?,
        },
        _ => return Err(ParquetError::UnknownType { field }),
    })
}

/// Refuses a logical type on a physical type that the format does not allow for it.
pub(crate) fn allowed(
    logical: Logical,
    physical: Physical,
    field: usize,
) -> Result<(), ParquetError> {
    let fits = match logical {
        Logical::String | Logical::Enum | Logical::Json | Logical::Bson => {
            physical == Physical::ByteArray
        }
        Logical::Uuid => physical == Physical::FixedLenByteArray { width: 16 },
        Logical::Float16 => physical == Physical::FixedLenByteArray { width: 2 },
        Logical::Interval => physical == Physical::FixedLenByteArray { width: 12 },
        Logical::Date
        | Logical::Time {
            unit: TimeUnit::Millisecond,
            ..
        }
        | Logical::Integer {
            bits: 8 | 16 | 32, ..
        } => physical == Physical::Int32,
        Logical::Time { .. } | Logical::Timestamp { .. } | Logical::Integer { .. } => {
            physical == Physical::Int64
        }
        Logical::Decimal { precision, scale } => {
            let digits = match physical {
                Physical::Int32 => 9,
                Physical::Int64 => 18,
                Physical::FixedLenByteArray { width } => fixed_digits(width),
                Physical::ByteArray => u64::from(u32::MAX),
                _ => 0,
            };
            precision >= 1 && scale <= precision && u64::from(precision) <= digits
        }
        Logical::Unknown => true,
    };
    if fits {
        Ok(())
    } else {
        Err(ParquetError::InvalidType { field })
    }
}

/// The decimal digits that a signed integer of `width` bytes holds: the whole part of
/// `(8 * width - 1) * log10(2)`.
fn fixed_digits(width: usize) -> u64 {
    // The logarithm of 2 to 27 places, which is exact enough for every width of 31 bits.
    const LOG2: u128 = 301_029_995_663_981_195_213_738_894;
    const SCALE: u128 = 1_000_000_000_000_000_000_000_000_000;
    let bits = u128::from(wide(width)).saturating_mul(8) - 1;
    u64::try_from(bits.saturating_mul(LOG2) / SCALE).unwrap_or(u64::MAX)
}

fn annotation(element: Element<'_>, field: usize) -> Result<Option<Annotation>, ParquetError> {
    // The logical type replaces the converted type where a file has both.
    if element.logical.is_some() {
        return Ok(element.logical);
    }
    let Some(converted) = element.converted else {
        return Ok(None);
    };
    let integer = |bits, signed| Annotation::Value(Logical::Integer { bits, signed });
    let time = |unit| Annotation::Value(Logical::Time { unit, utc: true });
    let stamp = |unit| Annotation::Value(Logical::Timestamp { unit, utc: true });
    Ok(Some(match converted {
        0 => Annotation::Value(Logical::String),
        1 | 2 => Annotation::Map,
        3 => Annotation::List,
        4 => Annotation::Value(Logical::Enum),
        5 => Annotation::Value(decimal(element.scale, element.precision, field)?),
        6 => Annotation::Value(Logical::Date),
        7 => time(TimeUnit::Millisecond),
        8 => time(TimeUnit::Microsecond),
        9 => stamp(TimeUnit::Millisecond),
        10 => stamp(TimeUnit::Microsecond),
        11 => integer(8, false),
        12 => integer(16, false),
        13 => integer(32, false),
        14 => integer(64, false),
        15 => integer(8, true),
        16 => integer(16, true),
        17 => integer(32, true),
        18 => integer(64, true),
        19 => Annotation::Value(Logical::Json),
        20 => Annotation::Value(Logical::Bson),
        21 => Annotation::Value(Logical::Interval),
        _ => return Err(ParquetError::UnknownType { field }),
    }))
}

/// A decimal type from its scale, which is zero where absent, and its precision.
fn decimal(
    scale: Option<i32>,
    precision: Option<i32>,
    field: usize,
) -> Result<Logical, ParquetError> {
    let invalid = ParquetError::InvalidType { field };
    let scale = u32::try_from(scale.unwrap_or(0)).map_err(|_| invalid)?;
    let precision = precision
        .and_then(|precision| u32::try_from(precision).ok())
        .ok_or(invalid)?;
    Ok(Logical::Decimal { precision, scale })
}

fn read_element<'a>(
    decoder: &mut Decoder<'a>,
    index: usize,
    meter: &mut Meter,
) -> Result<Element<'a>, ParquetError> {
    let mut element = Element::default();
    decoder.structure(meter, |decoder, id, kind, meter| {
        match id {
            1 => element.physical = Some(decoder.int32(kind)?),
            2 => element.width = Some(decoder.int32(kind)?),
            3 => element.repetition = Some(decoder.int32(kind)?),
            4 => element.name = Some(decoder.string(kind, meter)?),
            5 => element.children = Some(decoder.int32(kind)?),
            6 => element.converted = Some(decoder.int32(kind)?),
            7 => element.scale = Some(decoder.int32(kind)?),
            8 => element.precision = Some(decoder.int32(kind)?),
            10 => element.logical = Some(read_logical(decoder, kind, index, meter)?),
            _ => return Ok(false),
        }
        Ok(true)
    })?;
    Ok(element)
}

/// Reads the union of a logical type, which has exactly one member.
fn read_logical(
    decoder: &mut Decoder<'_>,
    kind: Kind,
    field: usize,
    meter: &mut Meter,
) -> Result<Annotation, ParquetError> {
    let offset = decoder.offset();
    if kind != Kind::Struct {
        return Err(ParquetError::MalformedMetadata { offset });
    }
    let mut found = None;
    let mut members = 0_usize;
    decoder.structure(meter, |decoder, id, kind, meter| {
        members += 1;
        if kind != Kind::Struct {
            return Err(ParquetError::MalformedMetadata {
                offset: decoder.offset(),
            });
        }
        let value = |logical| Some(Annotation::Value(logical));
        found = match id {
            1 => value(Logical::String),
            2 => Some(Annotation::Map),
            3 => Some(Annotation::List),
            4 => value(Logical::Enum),
            5 => {
                let (mut scale, mut precision) = (None, None);
                decoder.structure(meter, |decoder, id, kind, _| {
                    match id {
                        1 => scale = Some(decoder.int32(kind)?),
                        2 => precision = Some(decoder.int32(kind)?),
                        _ => return Ok(false),
                    }
                    Ok(true)
                })?;
                // The scale is required here, and only the older annotation leaves it out.
                let scale = scale.ok_or(ParquetError::InvalidType { field })?;
                value(decimal(Some(scale), precision, field)?)
            }
            6 => value(Logical::Date),
            7 | 8 => {
                let (unit, utc) = read_time(decoder, field, meter)?;
                value(if id == 7 {
                    Logical::Time { unit, utc }
                } else {
                    Logical::Timestamp { unit, utc }
                })
            }
            10 => value(read_integer(decoder, field, meter)?),
            11 => value(Logical::Unknown),
            12 => value(Logical::Json),
            13 => value(Logical::Bson),
            14 => value(Logical::Uuid),
            15 => value(Logical::Float16),
            _ => return Err(ParquetError::UnknownType { field }),
        };
        // These members are empty structures, which the caller passes over.
        Ok(matches!(id, 5 | 7 | 8 | 10))
    })?;
    match (found, members) {
        (Some(annotation), 1) => Ok(annotation),
        _ => Err(ParquetError::MalformedMetadata { offset }),
    }
}

/// Reads the unit of a time or a timestamp, and whether it is adjusted to UTC.
fn read_time(
    decoder: &mut Decoder<'_>,
    field: usize,
    meter: &mut Meter,
) -> Result<(TimeUnit, bool), ParquetError> {
    let (mut unit, mut utc) = (None, None);
    let mut members = 0_usize;
    decoder.structure(meter, |decoder, id, kind, meter| {
        match id {
            1 => utc = Some(decoder.boolean(kind)?),
            2 if kind == Kind::Struct => {
                decoder.structure(meter, |decoder, id, kind, _| {
                    members += 1;
                    if kind != Kind::Struct {
                        return Err(ParquetError::MalformedMetadata {
                            offset: decoder.offset(),
                        });
                    }
                    unit = Some(match id {
                        1 => TimeUnit::Millisecond,
                        2 => TimeUnit::Microsecond,
                        3 => TimeUnit::Nanosecond,
                        _ => return Err(ParquetError::UnknownType { field }),
                    });
                    Ok(false)
                })?;
            }
            _ => return Ok(false),
        }
        Ok(true)
    })?;
    unit.zip(utc)
        .filter(|_| members == 1)
        .ok_or(ParquetError::InvalidType { field })
}

fn read_integer(
    decoder: &mut Decoder<'_>,
    field: usize,
    meter: &mut Meter,
) -> Result<Logical, ParquetError> {
    let (mut bits, mut signed) = (None, None);
    decoder.structure(meter, |decoder, id, kind, _| {
        match id {
            1 => bits = Some(decoder.int8(kind)?),
            2 => signed = Some(decoder.boolean(kind)?),
            _ => return Ok(false),
        }
        Ok(true)
    })?;
    match (bits, signed) {
        (Some(bits @ (8 | 16 | 32 | 64)), Some(signed)) => Ok(Logical::Integer {
            bits: bits.unsigned_abs(),
            signed,
        }),
        _ => Err(ParquetError::InvalidType { field }),
    }
}
