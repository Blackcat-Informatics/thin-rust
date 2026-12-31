// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Reads a stream and writes its schema and values as another stream.

use thin_rust_arrow_ipc::{
    Array, ArrowError, BatchWriter, DataType, Ending, Field, FieldSpec, IntervalUnit, Limits,
    Metadata, StreamReader, StreamWriter, Values, WriteLimits,
};

pub(crate) fn copy_stream(
    input: &[u8],
    limits: Limits,
    write_limits: WriteLimits,
) -> Result<Vec<u8>, ArrowError> {
    let mut reader = StreamReader::new(input, limits, Ending::Marker)?;
    let schema = reader.schema();
    let fields: Vec<_> = schema.fields().map(spec).collect();
    let mut output = Vec::new();
    let pairs = pairs(schema.metadata());
    let mut writer = StreamWriter::new(&fields, pairs, write_limits, &mut output)?;
    while let Some(batch) = reader.next_batch()? {
        writer.batch(&mut output, batch.rows(), |out| {
            batch
                .columns()
                .try_for_each(|column| copy(out, column.field(), &[column]))
        })?;
    }
    writer.finish(&mut output)?;
    Ok(output)
}

/// The lists of a schema live as long as the test.
fn pairs(metadata: Metadata<'_>) -> &[(&str, &[u8])] {
    metadata.collect::<Vec<_>>().leak()
}

fn spec<'a>(field: Field<'_, 'a>) -> FieldSpec<'a> {
    FieldSpec {
        name: field.name(),
        data_type: field.data_type(),
        nullable: field.is_nullable(),
        metadata: pairs(field.metadata()),
        children: field.children().map(spec).collect::<Vec<_>>().leak(),
    }
}

/// Writes one array, which the reader gives in parts where lists select them.
fn copy(
    out: &mut BatchWriter<'_>,
    field: Field<'_, '_>,
    parts: &[Array<'_, '_>],
) -> Result<(), ArrowError> {
    macro_rules! items {
        ($variant:ident) => {
            parts.iter().flat_map(|part| {
                let Values::$variant(values) = part.values() else {
                    unreachable!("the type of the field states the form of the values");
                };
                (0..part.len()).map(move |slot| {
                    // The member of a null struct can be null in a field without nulls.
                    let valid = part.is_valid(slot) || !field.is_nullable();
                    valid.then(|| values.get(slot).unwrap_or_default())
                })
            })
        };
    }
    match field.data_type() {
        DataType::Null => out.nulls(),
        DataType::Bool => out.bools(items!(Bool)),
        DataType::Int8 => out.fixed(items!(I8)),
        DataType::Int16 => out.fixed(items!(I16)),
        DataType::Int32
        | DataType::Date32
        | DataType::Time32(_)
        | DataType::Interval(IntervalUnit::YearMonth)
        | DataType::Decimal { bits: 32, .. } => out.fixed(items!(I32)),
        DataType::Int64
        | DataType::Date64
        | DataType::Time64(_)
        | DataType::Timestamp { .. }
        | DataType::Duration(_)
        | DataType::Decimal { bits: 64, .. } => out.fixed(items!(I64)),
        DataType::Decimal { bits: 128, .. } => out.fixed(items!(I128)),
        DataType::UInt8 => out.fixed(items!(U8)),
        DataType::UInt16 => out.fixed(items!(U16)),
        DataType::UInt32 => out.fixed(items!(U32)),
        DataType::UInt64 => out.fixed(items!(U64)),
        DataType::Float16 => out.fixed(items!(F16)),
        DataType::Float32 => out.fixed(items!(F32)),
        DataType::Float64 => out.fixed(items!(F64)),
        DataType::Interval(IntervalUnit::DayTime) => out.fixed(items!(DayTime)),
        DataType::Interval(IntervalUnit::MonthDayNano) => out.fixed(items!(MonthDayNano)),
        DataType::Decimal { .. } | DataType::FixedSizeBinary { .. } => {
            out.bytes(items!(FixedBinary))
        }
        DataType::Binary | DataType::LargeBinary => out.bytes(items!(Binary)),
        DataType::Utf8 | DataType::LargeUtf8 => out.texts(items!(Text)),
        DataType::Struct => {
            out.structs(parts.iter().flat_map(|part| {
                (0..part.len()).map(|slot| part.is_valid(slot) || !field.is_nullable())
            }))?;
            field.children().enumerate().try_for_each(|(index, child)| {
                let members: Vec<_> = parts
                    .iter()
                    .filter_map(|part| match part.values() {
                        Values::Struct(mut members) => members.nth(index),
                        _ => None,
                    })
                    .collect();
                copy(out, child, &members)
            })
        }
        data_type => {
            // Every list of one length has elements, also a null one.
            let fixed = matches!(data_type, DataType::FixedSizeList { .. });
            let mut elements = Vec::new();
            let mut lengths = Vec::new();
            for part in parts {
                let Values::Lists(lists) = part.values() else {
                    unreachable!("every other type is a list");
                };
                for slot in 0..part.len() {
                    let list = lists.get(slot).filter(|_| fixed || part.is_valid(slot));
                    let length = list.map(|list| list.len());
                    lengths.push(length.filter(|_| part.is_valid(slot)));
                    elements.extend(list);
                }
            }
            out.lists(lengths)?;
            field
                .children()
                .try_for_each(|child| copy(out, child, &elements))
        }
    }
}
