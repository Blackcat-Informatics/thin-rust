// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Written streams give their schema and values again, and what does not fit is refused.

#![forbid(unsafe_code)]

mod common;
#[path = "common/copy.rs"]
mod copy;

use common::{WIDE, render_stream};
use copy::copy_stream;
use thin_rust_arrow_ipc::{
    ArrowError, BatchWriter, DataType, Ending, FieldSpec, LimitKind, StreamReader, StreamWriter,
    TimeUnit, WriteLimits, read_schema,
};

const TABLE: &[u8] = &include!("fixtures/table.rs");
const ZERO_ROWS: &[u8] = &include!("fixtures/zero-rows.rs");
const EMPTY: &[u8] = &include!("fixtures/empty.rs");
const WRITTEN_TABLE: &[u8] = &include!("fixtures/written-table.rs");
const TYPES: &[u8] = &include!("fixtures/types.rs");

const LIMITS: WriteLimits = WriteLimits {
    output_bytes: 1 << 20,
    memory_bytes: 1 << 16,
    depth: 8,
    fields: 256,
    rows: 1 << 10,
    cells: 1 << 12,
    text_bytes: 1 << 12,
    work: 1 << 16,
};

const ENTRIES: FieldSpec<'_> = FieldSpec::new("entries", DataType::Struct)
    .required()
    .with_children(&[
        FieldSpec::new("key", DataType::Utf8).required(),
        FieldSpec::new("value", DataType::Int32),
    ]);
const MAP: DataType<'_> = DataType::Map { keys_sorted: false };

/// Writes one batch of `rows` rows whose only column is `field`.
fn one(
    field: FieldSpec<'_>,
    rows: usize,
    fill: impl FnOnce(&mut BatchWriter<'_>) -> Result<(), ArrowError>,
) -> Result<Vec<u8>, ArrowError> {
    let mut output = Vec::new();
    let mut writer = StreamWriter::new(&[field], &[], LIMITS, &mut output)?;
    writer.batch(&mut output, rows, fill)?;
    writer.finish(&mut output)?;
    Ok(output)
}

fn nulls(batch: &mut BatchWriter<'_>) -> Result<(), ArrowError> {
    batch.nulls()
}

#[test]
fn streams_of_another_implementation_are_written_with_the_same_schema_and_values()
-> Result<(), ArrowError> {
    for input in [TABLE, ZERO_ROWS, EMPTY, TYPES] {
        let written = copy_stream(input, WIDE, LIMITS)?;
        assert_eq!(
            render_stream(&written, WIDE, Ending::Marker),
            render_stream(input, WIDE, Ending::Marker)
        );
        let given = StreamReader::new(input, WIDE, Ending::Marker)?;
        let read = StreamReader::new(&written, WIDE, Ending::Marker)?;
        assert_eq!(given.schema().metadata(), read.schema().metadata());
        assert!(given.schema().fields().eq(read.schema().fields()));
        assert_eq!(copy_stream(input, WIDE, LIMITS)?, written);
    }
    Ok(())
}

#[test]
fn the_bytes_that_other_implementations_have_read_do_not_change() {
    assert_eq!(
        copy_stream(TABLE, WIDE, LIMITS).as_deref(),
        Ok(WRITTEN_TABLE)
    );
}

#[test]
fn the_schema_message_alone_is_a_stored_schema() -> Result<(), ArrowError> {
    let field = FieldSpec {
        metadata: &[("unit", b"none"), ("unit", &[0xff])],
        ..FieldSpec::new(
            "at",
            DataType::Timestamp {
                unit: TimeUnit::Nanosecond,
                timezone: Some("UTC"),
            },
        )
    };
    // The message starts at a position that is not a multiple of 8.
    let mut output = vec![7; 3];
    drop(StreamWriter::new(&[field], &[], LIMITS, &mut output)?);
    let schema = read_schema(&output[3..], WIDE)?;
    let read = schema.fields().next();
    assert_eq!(read.map(|read| read.data_type()), Some(field.data_type));
    let pairs: Vec<_> = read.into_iter().flat_map(|read| read.metadata()).collect();
    assert_eq!(pairs, field.metadata);
    Ok(())
}

#[test]
fn a_caller_can_stop_a_batch_and_write_another() -> Result<(), ArrowError> {
    #[derive(Debug, PartialEq)]
    enum Stop {
        Caller,
        Arrow(ArrowError),
    }
    impl From<ArrowError> for Stop {
        fn from(error: ArrowError) -> Self {
            Self::Arrow(error)
        }
    }
    let field = FieldSpec::new("n", DataType::Int64);
    // The rows of a stopped batch do not count.
    let limits = WriteLimits { rows: 2, ..LIMITS };
    let mut output = Vec::new();
    let mut writer = StreamWriter::new(&[field], &[], limits, &mut output)?;
    let before = output.clone();
    let stopped = writer.batch(&mut output, 2, |batch| {
        batch.fixed([Some(1_i64), None])?;
        Err(Stop::Caller)
    });
    assert_eq!(stopped, Err(Stop::Caller));
    assert_eq!(output, before);
    // The caller takes the bytes away between two calls.
    let mut stream = core::mem::take(&mut output);
    writer.batch(&mut output, 2, |batch| batch.fixed([None, Some(2_i64)]))?;
    writer.finish(&mut output)?;
    stream.extend(output);
    assert_eq!(
        render_stream(&stream, WIDE, Ending::Marker).as_deref(),
        Ok("n [null, 2]\n")
    );
    Ok(())
}

#[test]
fn a_refusal_stands_when_the_caller_ignores_it() {
    let field = FieldSpec::new("n", DataType::Int64);
    let result = one(field, 1, |batch| {
        let refused = batch.fixed([Some(1_i32)]);
        assert_eq!(refused, Err(ArrowError::WrongValues { field: 0 }));
        assert_eq!(batch.fixed([Some(1_i64)]), refused);
        Ok(())
    });
    assert_eq!(result, Err(ArrowError::WrongValues { field: 0 }));
}

#[test]
fn values_of_another_form_are_refused() {
    let list = [FieldSpec::new("item", DataType::Int8)];
    let wrong = Err(ArrowError::WrongValues { field: 0 });
    let int = FieldSpec::new("", DataType::Int64);
    let text = FieldSpec::new("", DataType::Utf8);
    let bytes = FieldSpec::new("", DataType::Binary);
    let list = FieldSpec::new("", DataType::List).with_children(&list);
    assert_eq!(one(int, 1, |batch| batch.fixed([Some(1_u64)])), wrong);
    assert_eq!(one(int, 1, |batch| batch.bools([Some(true)])), wrong);
    assert_eq!(one(int, 1, |batch| batch.lists([Some(1)])), wrong);
    assert_eq!(one(int, 1, |batch| batch.structs([true])), wrong);
    assert_eq!(one(int, 1, nulls), wrong);
    assert_eq!(one(text, 1, |batch| batch.bytes([Some(b"a")])), wrong);
    assert_eq!(one(bytes, 1, |batch| batch.texts([Some("a")])), wrong);
    assert_eq!(one(list, 1, |batch| batch.fixed([Some(1_i8)])), wrong);
}

#[test]
fn each_slot_needs_one_value_and_each_field_one_array() {
    let field = FieldSpec::new("", DataType::Int64);
    let count = Err(ArrowError::SlotCount {
        field: 0,
        expected: 2,
    });
    assert_eq!(one(field, 2, |batch| batch.fixed([Some(1_i64)])), count);
    assert_eq!(one(field, 2, |batch| batch.fixed([Some(1_i64); 3])), count);
    assert_eq!(
        one(field, 1, |_| Ok(())),
        Err(ArrowError::MissingArray { field: 0 })
    );
    assert_eq!(
        one(field, 1, |batch| {
            batch.fixed([Some(1_i64)])?;
            batch.fixed([Some(1_i64)])
        }),
        Err(ArrowError::ExtraArray { fields: 1 })
    );
}

#[test]
fn a_null_is_refused_where_the_field_has_none() {
    let refused = Err(ArrowError::NullSlot { field: 0, slot: 1 });
    let int = FieldSpec::new("", DataType::Int64).required();
    let null = FieldSpec::new("", DataType::Null).required();
    assert_eq!(
        one(int, 2, |batch| batch.fixed([Some(1_i64), None])),
        refused
    );
    assert!(one(int, 2, |batch| batch.fixed([Some(1_i64); 2])).is_ok());
    assert_eq!(
        one(null, 1, nulls),
        Err(ArrowError::NullSlot { field: 0, slot: 0 })
    );
}

#[test]
fn values_of_one_length_must_have_it() {
    let refused = Err(ArrowError::ValueLength {
        field: 0,
        slot: 0,
        expected: 2,
        found: 3,
    });
    let bytes = FieldSpec::new("", DataType::FixedSizeBinary { width: 2 });
    let item = [FieldSpec::new("item", DataType::Int8)];
    let lists = FieldSpec::new("", DataType::FixedSizeList { length: 2 }).with_children(&item);
    assert_eq!(one(bytes, 1, |batch| batch.bytes([Some([0; 3])])), refused);
    assert_eq!(one(lists, 1, |batch| batch.lists([Some(3)])), refused);
}

#[test]
fn offsets_that_the_type_cannot_hold_are_refused() {
    const MOST: usize = 0x7fff_ffff;
    let item = [FieldSpec::new("item", DataType::Null)];
    let narrow = FieldSpec::new("", DataType::List).with_children(&item);
    let wide = FieldSpec::new("", DataType::LargeList).with_children(&item);
    let elements = |length| {
        move |batch: &mut BatchWriter<'_>| {
            batch.lists([Some(length), Some(1)])?;
            batch.nulls()
        }
    };
    assert_eq!(
        one(narrow, 2, elements(MOST)),
        Err(ArrowError::OffsetRange { field: 0, slot: 1 })
    );
    // Offsets that fit go on to the limit of the caller.
    for field in [(narrow, MOST - 1), (wide, MOST)] {
        assert!(matches!(
            one(field.0, 2, elements(field.1)),
            Err(ArrowError::Limit {
                kind: LimitKind::Cells,
                ..
            })
        ));
    }
}

#[test]
fn a_schema_that_the_format_does_not_allow_is_refused() {
    let item = [FieldSpec::new("item", DataType::Int8)];
    let decimal = |bits, precision| DataType::Decimal {
        bits,
        precision,
        scale: 0,
    };
    let nullable_entries = [FieldSpec {
        nullable: true,
        ..ENTRIES
    }];
    let nullable_key = [FieldSpec {
        children: &[
            FieldSpec::new("key", DataType::Utf8),
            FieldSpec::new("value", DataType::Int32),
        ],
        ..ENTRIES
    }];
    let no_value = [FieldSpec {
        children: &[FieldSpec::new("key", DataType::Utf8).required()],
        ..ENTRIES
    }];
    let invalid = [
        FieldSpec::new("", decimal(128, 39)),
        FieldSpec::new("", decimal(128, 0)),
        FieldSpec::new("", decimal(16, 1)),
        FieldSpec::new("", DataType::Time32(TimeUnit::Nanosecond)),
        FieldSpec::new("", DataType::Time64(TimeUnit::Second)),
        FieldSpec::new("", DataType::List),
        FieldSpec::new("", DataType::Int8).with_children(&item),
        FieldSpec::new("", MAP).with_children(&item),
        FieldSpec::new("", MAP).with_children(&nullable_entries),
        FieldSpec::new("", MAP).with_children(&nullable_key),
        FieldSpec::new("", MAP).with_children(&no_value),
        FieldSpec::new("", DataType::FixedSizeList { length: 1 << 31 }).with_children(&item),
        FieldSpec::new("", DataType::FixedSizeBinary { width: 1 << 31 }),
    ];
    for field in invalid {
        let mut output = vec![1];
        let refused = StreamWriter::new(&[field], &[], LIMITS, &mut output);
        assert_eq!(refused.err(), Some(ArrowError::InvalidType { field: 0 }));
        assert_eq!(output, [1]);
    }
    let map = FieldSpec::new("", MAP).with_children(&[ENTRIES]);
    assert!(StreamWriter::new(&[map], &[], LIMITS, &mut Vec::new()).is_ok());
    let view = FieldSpec::new("", DataType::Utf8View);
    let refused = StreamWriter::new(&[view], &[], LIMITS, &mut Vec::new());
    assert_eq!(
        refused.err(),
        Some(ArrowError::UnsupportedType { field: 0 })
    );
}

#[test]
fn each_limit_admits_what_a_stream_uses_and_refuses_one_less() -> Result<(), ArrowError> {
    type Set = fn(&mut WriteLimits, usize);
    let sets: [(LimitKind, Set); 8] = [
        (LimitKind::Output, |limits, most| {
            limits.output_bytes = most as u64;
        }),
        (LimitKind::Memory, |limits, most| limits.memory_bytes = most),
        (LimitKind::Depth, |limits, most| limits.depth = most),
        (LimitKind::Fields, |limits, most| limits.fields = most),
        (LimitKind::Rows, |limits, most| limits.rows = most as u64),
        (LimitKind::Cells, |limits, most| limits.cells = most as u64),
        (LimitKind::Text, |limits, most| {
            limits.text_bytes = most as u64;
        }),
        (LimitKind::Work, |limits, most| limits.work = most as u64),
    ];
    let whole = copy_stream(TABLE, WIDE, LIMITS)?;
    for (kind, set) in sets {
        let copy = |most| {
            let mut limits = LIMITS;
            set(&mut limits, most);
            copy_stream(TABLE, WIDE, limits)
        };
        let least = (0..=whole.len())
            .find(|&most| copy(most).is_ok())
            .unwrap_or_default();
        assert_eq!(copy(least).as_ref(), Ok(&whole), "{kind}");
        assert!(
            matches!(copy(least - 1), Err(ArrowError::Limit { kind: found, .. }) if found == kind),
            "{kind}"
        );
        let used = match kind {
            LimitKind::Output => whole.len(),
            LimitKind::Depth => 2,
            LimitKind::Fields => 8,
            LimitKind::Rows => 4,
            // 23 slots in the first batch and 9 in the second.
            LimitKind::Cells => 32,
            // 27 bytes of names, 26 of metadata and 14 of values.
            LimitKind::Text => 67,
            // 8 fields, 3 pairs, 8 arrays and 17 buffers in each batch, the slots and the
            // bytes of the values.
            LimitKind::Work => 8 + 3 + 2 * (8 + 17) + 32 + 14,
            _ => least,
        };
        assert_eq!(least, used, "{kind}");
    }
    Ok(())
}

/// Limits that never refuse before the format does.
const OPEN: WriteLimits = WriteLimits {
    output_bytes: u64::MAX,
    rows: u64::MAX,
    cells: u64::MAX,
    work: u64::MAX,
    ..LIMITS
};

#[test]
fn counts_that_the_format_or_the_target_cannot_hold_are_refused() -> Result<(), ArrowError> {
    let refused = |fields: &[FieldSpec<'_>], rows, fill: fn(&mut BatchWriter<'_>) -> _| {
        let mut output = Vec::new();
        let mut writer = StreamWriter::new(fields, &[], OPEN, &mut output)?;
        Ok(writer.batch(&mut output, rows, fill).err())
    };
    // The size of the values passes the address space.
    let int = [FieldSpec::new("", DataType::Int64).required()];
    let error = refused(&int, usize::MAX / 4, |batch| batch.fixed([Some(1_i64)]))?;
    assert!(matches!(error, Some(ArrowError::Storage { .. })));
    // A 32-bit target has no such counts.
    let (Ok(rows), Ok(most)) = (usize::try_from(1_u64 << 63), usize::try_from(i64::MAX)) else {
        return Ok(());
    };
    let limit = |kind| move |error| matches!(error, ArrowError::Limit { kind: found, limit, .. } if found == kind && limit == i64::MAX.cast_unsigned());
    assert!(refused(&[], rows, |_| Ok(()))?.is_some_and(limit(LimitKind::Rows)));
    assert_eq!(refused(&[], most, |_| Ok(()))?, None);
    let item = [FieldSpec::new("", DataType::Null)];
    let list = FieldSpec::new("", DataType::LargeList).with_children(&item);
    let error = refused(&[list], 1, |batch| {
        batch.lists([Some(usize::MAX / 2)])?;
        batch.nulls()
    })?;
    assert!(error.is_some_and(limit(LimitKind::Cells)));
    Ok(())
}

#[test]
fn the_output_never_reserves_more_than_its_limit() -> Result<(), ArrowError> {
    let field = FieldSpec::new("", DataType::Binary);
    let mut output = Vec::new();
    let limits = WriteLimits {
        output_bytes: 2_000,
        ..LIMITS
    };
    let mut writer = StreamWriter::new(&[field], &[], limits, &mut output)?;
    let result = writer.batch(&mut output, 100, |batch| {
        batch.bytes((0..100).map(|_| Some([1; 64])))
    });
    assert!(matches!(
        result,
        Err(ArrowError::Limit {
            kind: LimitKind::Output,
            limit: 2_000,
            ..
        })
    ));
    assert!(output.capacity() <= 2_000);
    Ok(())
}
