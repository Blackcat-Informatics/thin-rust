// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Schema-only streams that pyarrow writes with the fault, and their controls. Each control
//! differs from its fault only in the value that the reader must accept.

#![forbid(unsafe_code)]

use thin_rust_arrow_ipc::Limits;

const WIDE: Limits = Limits {
    input_bytes: 1 << 20,
    decoded_bytes: 1 << 20,
    memory_bytes: 1 << 20,
    depth: 16,
    fields: 256,
    rows: 1 << 16,
    cells: 1 << 16,
    text_bytes: 1 << 16,
    work: 1 << 20,
};
use thin_rust_arrow_ipc::{ArrowError, DataType, Ending, StreamReader};

const BIG_ENDIAN: &[u8] = &include!("fixtures/schema-big-endian.rs");
const FEATURE: &[u8] = &include!("fixtures/schema-feature.rs");
const MAP_ENTRIES: &[u8] = &include!("fixtures/schema-map-entries.rs");
const MAP_NULLABLE_ENTRIES: &[u8] = &include!("fixtures/schema-map-nullable-entries.rs");
const MAP_NULLABLE_KEY: &[u8] = &include!("fixtures/schema-map-nullable-key.rs");
const RUN_END_INT32: &[u8] = &include!("fixtures/schema-run-end-int32.rs");
const RUN_END_UTF8: &[u8] = &include!("fixtures/schema-run-end-utf8.rs");
const UNION_IDS: &[u8] = &include!("fixtures/schema-union-ids.rs");
const UNION_ID_256: &[u8] = &include!("fixtures/schema-union-id-256.rs");
const UNION_IDS_REPEATED: &[u8] = &include!("fixtures/schema-union-ids-repeated.rs");

fn schema_of(input: &[u8]) -> Result<DataType<'_>, ArrowError> {
    let reader = StreamReader::new(input, WIDE, Ending::Marker)?;
    let first = reader.schema().fields().next();
    Ok(first.map_or(DataType::Null, |field| field.data_type()))
}

#[test]
fn a_map_whose_entries_are_nullable_is_refused_and_its_control_reads() {
    assert!(matches!(schema_of(MAP_ENTRIES), Ok(DataType::Map { .. })));
    assert_eq!(
        schema_of(MAP_NULLABLE_ENTRIES),
        Err(ArrowError::InvalidType { field: 0 })
    );
}

#[test]
fn a_map_whose_key_is_nullable_is_refused() {
    assert_eq!(
        schema_of(MAP_NULLABLE_KEY),
        Err(ArrowError::InvalidType { field: 0 })
    );
}

#[test]
fn run_ends_of_another_type_are_refused_and_signed_integers_read() {
    assert!(matches!(
        schema_of(RUN_END_INT32),
        Ok(DataType::RunEndEncoded)
    ));
    assert_eq!(
        schema_of(RUN_END_UTF8),
        Err(ArrowError::InvalidType { field: 0 })
    );
}

#[test]
fn a_union_type_number_above_127_is_refused_and_a_valid_one_reads() {
    assert!(matches!(schema_of(UNION_IDS), Ok(DataType::Union { .. })));
    assert_eq!(
        schema_of(UNION_ID_256),
        Err(ArrowError::InvalidType { field: 0 })
    );
}

#[test]
fn union_type_numbers_that_repeat_are_refused() {
    assert_eq!(
        schema_of(UNION_IDS_REPEATED),
        Err(ArrowError::InvalidType { field: 0 })
    );
}

#[test]
fn a_big_endian_schema_is_refused_and_a_feature_the_reader_lacks_is_refused() {
    assert!(matches!(
        schema_of(BIG_ENDIAN),
        Err(ArrowError::UnsupportedByteOrder { .. })
    ));
    assert!(matches!(
        schema_of(FEATURE),
        Err(ArrowError::UnsupportedFeature { feature: 99, .. })
    ));
}
