// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Files that pyarrow 20.0.0 wrote give their schema and the values that it was given.

#![forbid(unsafe_code)]

mod common;
#[path = "common/text.rs"]
mod text;

use common::WIDE;
use text::{column, schema};
use thin_rust_parquet::{Event, ParquetError, ParquetFile};

const FLAT: &[u8] = &include!("fixtures/flat.rs");
const FLAT_ARROW_SCHEMA: &[u8] = &include!("fixtures/flat-arrow-schema.rs");
const NESTED: &[u8] = &include!("fixtures/nested.rs");
const NESTED_V2: &[u8] = &include!("fixtures/nested-v2.rs");
const BOOLEANS_V2: &[u8] = &include!("fixtures/booleans-v2.rs");
const EMPTY: &[u8] = &include!("fixtures/empty.rs");
const INT96: &[u8] = &include!("fixtures/int96.rs");
const COMPRESSED: &[u8] = &include!("fixtures/compressed.rs");

const FLAT_SCHEMA: [&str; 12] = [
    "id Int32",
    "big Int64?",
    "flag Boolean?",
    "single Float?",
    "double Double?",
    "name ByteArray:String?",
    "raw ByteArray?",
    "four FixedLenByteArray { width: 4 }?",
    "price FixedLenByteArray { width: 4 }:decimal(9,2)?",
    "day Int32:Date?",
    "at Int64:Timestamp { unit: Microsecond, utc: true }?",
    "small Int32:Integer { bits: 8, signed: false }?",
];

#[test]
fn the_footer_gives_the_schema_rows_and_metadata_without_a_page() -> Result<(), ParquetError> {
    // Every byte of the pages is changed, so nothing but the footer can have been read.
    let footer = u32::from_le_bytes(*FLAT[FLAT.len() - 8..].first_chunk().expect("four bytes"));
    let mut bytes = FLAT.to_vec();
    let end = FLAT.len() - 8 - footer as usize;
    bytes[4..end].fill(0xff);
    let file = ParquetFile::open(&bytes, WIDE)?;
    assert_eq!(schema(&file), FLAT_SCHEMA);
    assert_eq!((file.rows(), file.columns(), file.row_groups()), (3, 12, 2));
    assert_eq!(file.row_group_rows(0), Some(2));
    assert_eq!(file.row_group_rows(1), Some(1));
    assert_eq!(file.row_group_rows(2), None);
    let mut keys = file.metadata().map(|(key, value)| (key, value.is_some()));
    assert!(keys.any(|entry| entry == ("note", true)));
    Ok(())
}

#[test]
fn the_arrow_schema_of_the_metadata_is_decoded() -> Result<(), ParquetError> {
    let mut file = ParquetFile::open(FLAT, WIDE)?;
    assert_eq!(file.arrow_schema()?.as_deref(), Some(FLAT_ARROW_SCHEMA));
    Ok(())
}

#[test]
fn flat_columns_give_their_values_and_nulls_group_by_group() -> Result<(), ParquetError> {
    let mut file = ParquetFile::open(FLAT, WIDE)?;
    let groups = [
        [
            "1 -2",
            "10 _0",
            "true _0",
            "1.5 _0",
            "_0 2.5",
            "'ab' ''",
            "x00ff _0",
            "x7778797a _0",
            "x000004d2 _0",
            "0 _0",
            "1 _0",
            "0 200",
        ],
        [
            "3",
            "-30",
            "false",
            "-0.25",
            "-8",
            "_0",
            "x",
            "x31323334",
            "xfffffffb",
            "-1",
            "-1",
            "_0",
        ],
    ];
    for (group, columns) in groups.iter().enumerate() {
        for (index, expected) in columns.iter().enumerate() {
            assert_eq!(
                column(&mut file, group, index)?,
                *expected,
                "column {index}"
            );
        }
    }
    Ok(())
}

#[test]
fn nested_columns_give_the_same_parts_from_both_page_versions() -> Result<(), ParquetError> {
    // Each fixture has many pages, and a row with a list can span two of them.
    let expected = [
        "[ 1 _1 2 ] [ ] _0 [ 3 ]",
        "[ [ 'a' 'b' ] _1 ] [ [ ] ] [ ] _0",
        "1 _0 _1 4",
        "[ true false ] _0 [ ] [ true ]",
        "[ 'x' 'y' ] _0 [ ] [ 'z' ]",
        "[ 1 _1 ] _0 [ ] [ 9 ]",
    ];
    for bytes in [NESTED, NESTED_V2] {
        let mut file = ParquetFile::open(bytes, WIDE)?;
        assert_eq!(
            schema(&file),
            [
                "numbers list<Int32?>?",
                "deep list<list<ByteArray:String>?>?",
                "pair struct<a:Int32?,b:list<Boolean>>?",
                "tags map<ByteArray:String,Int64?>?",
            ]
        );
        for (index, expected) in expected.iter().enumerate() {
            assert_eq!(column(&mut file, 0, index)?, *expected, "column {index}");
        }
    }
    Ok(())
}

#[test]
fn booleans_in_runs_and_the_old_96_bit_values_are_read() -> Result<(), ParquetError> {
    let mut file = ParquetFile::open(BOOLEANS_V2, WIDE)?;
    let expected = format!("{}false true _0 false", "true ".repeat(20));
    assert_eq!(column(&mut file, 0, 0)?, expected);
    // A day and a second after 1970-01-01: 1 000 000 000 nanoseconds of Julian day
    // 2 440 589.
    let mut file = ParquetFile::open(INT96, WIDE)?;
    assert_eq!(column(&mut file, 0, 0)?, "x00ca9a3b000000008d3d2500");
    Ok(())
}

#[test]
fn a_table_without_rows_has_its_schema_and_no_value() -> Result<(), ParquetError> {
    let mut file = ParquetFile::open(EMPTY, WIDE)?;
    assert_eq!(schema(&file), FLAT_SCHEMA);
    assert_eq!(file.rows(), 0);
    for group in 0..file.row_groups() {
        for index in 0..file.columns() {
            assert_eq!(column(&mut file, group, index)?, "");
        }
    }
    Ok(())
}

#[test]
fn a_caller_can_stop_at_a_list_and_read_another_column() -> Result<(), ParquetError> {
    let mut file = ParquetFile::open(NESTED, WIDE)?;
    let mut parts = file.column(0, 0)?;
    assert!(parts.any(|part| part == Ok(Event::Close)));
    assert_eq!(column(&mut file, 0, 2)?, "1 _0 _1 4");
    // A refusal ends the parts of its reader.
    let mut file = ParquetFile::open(COMPRESSED, WIDE)?;
    assert!(matches!(
        file.column(0, 0),
        Err(ParquetError::UnsupportedCompression {
            column: 0,
            codec: 1
        })
    ));
    Ok(())
}
