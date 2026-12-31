// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Streams of another implementation give their schema and the values that it was given.

#![forbid(unsafe_code)]

mod common;

use common::{WIDE, render_stream};
use thin_rust_arrow_ipc::{
    ArrayFault, ArrowError, DataType, Ending, IntervalUnit, StreamReader, TimeUnit, Values,
    read_schema,
};

const TABLE: &[u8] = &include!("fixtures/table.rs");
const EMPTY: &[u8] = &include!("fixtures/empty.rs");
const ZERO_ROWS: &[u8] = &include!("fixtures/zero-rows.rs");
const TYPES: &[u8] = &include!("fixtures/types.rs");
const LATE_OFFSETS: &[u8] = &include!("fixtures/late-offsets.rs");
const V4: &[u8] = &include!("fixtures/v4.rs");
const PARQUET_SCHEMA: &[u8] = &include!("fixtures/parquet-schema.rs");

#[test]
fn a_schema_gives_names_types_nullability_and_metadata_before_any_value() -> Result<(), ArrowError>
{
    // Nothing but the schema message is in the input, so no batch can have been read.
    let reader = StreamReader::new(EMPTY, WIDE, Ending::Marker)?;
    let schema = reader.schema();
    let fields: Vec<_> = schema
        .fields()
        .map(|field| (field.name(), field.data_type(), field.is_nullable()))
        .collect();
    let decimal = DataType::Decimal {
        bits: 128,
        precision: 9,
        scale: 2,
    };
    assert_eq!(
        fields,
        [
            ("id", DataType::Int64, false),
            ("name", DataType::Utf8, true),
            ("price", decimal, true),
            ("tags", DataType::List, true),
            ("point", DataType::Struct, true),
        ]
    );
    let children: Vec<_> = schema
        .fields()
        .flat_map(|field| field.children())
        .map(|field| (field.name(), field.data_type(), field.is_nullable()))
        .collect();
    assert_eq!(
        children,
        [
            ("item", DataType::Utf8, true),
            ("x", DataType::Float64, false),
            ("ok", DataType::Bool, true),
        ]
    );
    assert_eq!(schema.metadata().get("origin"), Some(&b"fixture"[..]));
    assert_eq!(schema.metadata().get("raw"), Some(&[0xff, 0][..]));
    assert_eq!(schema.metadata().len(), 2);
    let name = schema.fields().nth(1).map(|field| field.metadata());
    assert_eq!(name.and_then(|pairs| pairs.get("unit")), Some(&b"none"[..]));
    Ok(())
}

#[test]
fn batches_give_values_nulls_lists_structs_and_unscaled_decimals() {
    let expected = "\
id [1, 2, 3]
name [\"alpha\", null, \"grün\"]
price [1250, -1, null]
tags [[\"a\", null], null, []]
point [{x: 1.5, ok: true}, {x: -2.0, ok: null}, null]
id [4]
name [\"\"]
price [999999999]
tags [[\"b\", \"cd\"]]
point [{x: 0.25, ok: false}]
";
    let read = render_stream(TABLE, WIDE, Ending::Marker);
    assert_eq!(read.as_deref(), Ok(expected));
}

#[test]
fn a_stream_without_rows_differs_from_one_without_batches() {
    assert_eq!(
        render_stream(EMPTY, WIDE, Ending::Marker).as_deref(),
        Ok("")
    );
    assert_eq!(
        render_stream(ZERO_ROWS, WIDE, Ending::Marker).as_deref(),
        Ok("id []\nname []\nprice []\ntags []\npoint []\n")
    );
}

#[test]
fn every_other_decoded_type_gives_its_values() {
    let one_and_a_half = |sign: u8, first: u8| {
        let mut bytes = [sign; 32];
        bytes[0] = first;
        format!("{bytes:?}")
    };
    let expected = format!(
        "\
null [null, null, null]
i8 [-128, null, 127]
i16 [-32768, null, 32767]
i32 [-2147483648, null, 2147483647]
u8 [0, null, 255]
u16 [0, null, 65535]
u32 [0, null, 4294967295]
u64 [0, null, 18446744073709551615]
f16 [15360, null, 49152]
f32 [1.5, null, -0.5]
bin [[0, 255], null, []]
lbin [[1], null, [2, 3]]
ltext [\"é\", null, \"z\"]
fixed [[97, 98, 99], null, [120, 121, 122]]
d256 [{}, null, {}]
date32 [0, null, 20000]
date64 [0, null, 86400000]
t32 [1, null, 2]
t64 [1, null, 2]
ts [1, null, 2]
tsn [1, null, 2]
dur [1, null, 2]
mdn [MonthDayNano {{ months: 1, days: -2, nanoseconds: 3 }}, null, MonthDayNano {{ months: 4, days: 5, nanoseconds: -6 }}]
llist [[1], null, [2, 3]]
flist [[1, 2], null, [3, 4]]
map [[{{key: \"a\", value: 1}}], null, [{{key: \"b\", value: null}}, {{key: \"c\", value: 3}}]]
nested [[[1], null], null, [[], [2, 3]]]
",
        one_and_a_half(0, 15),
        one_and_a_half(0xff, 0xf1),
    );
    let read = render_stream(TYPES, WIDE, Ending::Marker);
    assert_eq!(read.as_deref(), Ok(expected.as_str()));
}

#[test]
fn parameters_of_types_are_reported() -> Result<(), ArrowError> {
    let reader = StreamReader::new(TYPES, WIDE, Ending::Marker)?;
    let of = |name| {
        reader
            .schema()
            .fields()
            .find(|field| field.name() == name)
            .map(|field| field.data_type())
    };
    let timestamp = |unit, timezone| Some(DataType::Timestamp { unit, timezone });
    assert_eq!(
        of("ts"),
        timestamp(TimeUnit::Nanosecond, Some("Europe/Paris"))
    );
    assert_eq!(of("tsn"), timestamp(TimeUnit::Second, None));
    assert_eq!(of("t32"), Some(DataType::Time32(TimeUnit::Millisecond)));
    assert_eq!(of("t64"), Some(DataType::Time64(TimeUnit::Microsecond)));
    assert_eq!(of("dur"), Some(DataType::Duration(TimeUnit::Microsecond)));
    assert_eq!(of("date64"), Some(DataType::Date64));
    assert_eq!(of("fixed"), Some(DataType::FixedSizeBinary { width: 3 }));
    assert_eq!(of("flist"), Some(DataType::FixedSizeList { length: 2 }));
    assert_eq!(of("map"), Some(DataType::Map { keys_sorted: false }));
    let decimal = DataType::Decimal {
        bits: 256,
        precision: 40,
        scale: 1,
    };
    assert_eq!(of("d256"), Some(decimal));
    Ok(())
}

/// The other two interval units have no writer in the implementation that wrote the
/// fixtures. Its interval column holds enough bytes for them when the unit is changed.
#[test]
fn the_two_shorter_intervals_are_read() {
    let mut seen = [false; 2];
    for at in 0..TYPES.len() {
        for (unit, seen) in seen.iter_mut().enumerate() {
            if TYPES[at] != 2 {
                continue;
            }
            let mut changed = TYPES.to_vec();
            changed[at] = u8::try_from(unit).unwrap_or_default();
            let Ok(mut reader) = StreamReader::new(&changed, WIDE, Ending::Marker) else {
                continue;
            };
            let wanted = [IntervalUnit::YearMonth, IntervalUnit::DayTime][unit];
            let position = reader
                .schema()
                .fields()
                .position(|field| field.data_type() == DataType::Interval(wanted));
            let (Some(position), Ok(Some(batch))) = (position, reader.next_batch()) else {
                continue;
            };
            let values = batch.columns().nth(position).map(|column| column.values());
            *seen = match values {
                Some(Values::I32(months)) => months.iter().eq([1, -2, 3]),
                Some(Values::DayTime(times)) => times
                    .get(0)
                    .is_some_and(|time| (time.days, time.milliseconds) == (1, -2)),
                _ => false,
            };
        }
    }
    assert_eq!(seen, [true; 2]);
}

#[test]
fn bytes_below_a_null_can_be_anything_and_offsets_can_start_late() {
    // The writer of the fixture gave the list offsets 1, 2, 2 and 4 to three elements, so
    // the last list ends beyond them.
    assert!(matches!(
        render_stream(LATE_OFFSETS, WIDE, Ending::Marker),
        Err(ArrowError::InvalidArray {
            field: 2,
            fault: ArrayFault::Length,
            ..
        })
    ));
    let offsets: Vec<u8> = [1_i32, 2, 2, 4].map(i32::to_le_bytes).concat();
    let mut stream = LATE_OFFSETS.to_vec();
    let at = stream.windows(16).position(|part| part == offsets);
    stream[at.unwrap_or_default() + 12] = 3;
    assert_eq!(
        render_stream(&stream, WIDE, Ending::Marker).as_deref(),
        Ok("text [\"a\", null, \"b\"]\nlists [[2], [], [3]]\n")
    );
}

#[test]
fn metadata_version_4_is_read() {
    assert_eq!(
        render_stream(V4, WIDE, Ending::Marker).as_deref(),
        Ok("value [1, null]\n")
    );
}

#[test]
fn the_schema_that_a_parquet_file_carries_is_read_alone() -> Result<(), ArrowError> {
    let stored = read_schema(PARQUET_SCHEMA, WIDE)?;
    let reader = StreamReader::new(TABLE, WIDE, Ending::Marker)?;
    assert_eq!(&stored, reader.schema());
    Ok(())
}

/// Polars writes the schema of a Parquet file with a metadata size that is not a multiple
/// of 8. A stored schema is read as written, while a stream keeps the padding.
#[test]
fn a_stored_schema_from_polars_is_read_unpadded() -> Result<(), ArrowError> {
    const POLARS: &[u8] = &include!("fixtures/polars-parquet-schema.rs");
    let schema = read_schema(POLARS, WIDE)?;
    let names: Vec<_> = schema.fields().map(|field| field.name()).collect();
    assert_eq!(names, ["a", "s", "l", "st", "b"]);
    Ok(())
}
