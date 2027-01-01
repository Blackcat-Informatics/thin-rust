// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The memory limit of a writer bounds what it reserves, and a refusal gives it back.

#![forbid(unsafe_code)]

use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow};
use thin_rust_parquet::{
    Event, FieldSpec, LimitKind, Logical, ParquetError, ParquetWriter, Physical, WriteLimits,
};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

const FIELDS: [FieldSpec<'_>; 2] = [
    FieldSpec::new("n", Physical::Int64, None),
    FieldSpec::new("t", Physical::ByteArray, Some(Logical::String)),
];

const fn limits(memory_bytes: usize) -> WriteLimits {
    WriteLimits {
        output_bytes: 1 << 22,
        memory_bytes,
        depth: 4,
        fields: 4,
        rows: 1 << 20,
        cells: 1 << 20,
        text_bytes: 1 << 20,
        work: 1 << 22,
    }
}

/// Writes a row group whose levels do not fall into runs, so that each buffer grows.
fn group(
    writer: &mut ParquetWriter<'_>,
    file: &mut Vec<u8>,
    rows: usize,
) -> Result<(), ParquetError> {
    let null = Event::Null { depth: 0 };
    writer.row_group(file, rows, |group| {
        group.column((0..rows).map(|row| if row % 3 == 0 { null } else { Event::Int64(7) }))?;
        group.column((0..rows).map(|row| {
            if row % 2 == 0 {
                null
            } else {
                Event::Text("text")
            }
        }))
    })
}

#[test]
fn the_memory_limit_bounds_all_that_is_reserved_and_a_higher_one_admits_no_less()
-> Result<(), ParquetError> {
    let mut file = Vec::with_capacity(1 << 20);
    let mut admitted = false;
    for memory in (0..60_000).step_by(37) {
        file.clear();
        let window = CurrentThreadWindow::open();
        let result = ParquetWriter::new(&FIELDS, &[], limits(memory), &mut file)
            .and_then(|mut writer| group(&mut writer, &mut file, 1000).map(|()| writer))
            .and_then(|writer| writer.finish(&mut file));
        let peak = window.close().peak_working_bytes;
        assert!(
            usize::try_from(peak).is_ok_and(|peak| peak <= memory),
            "{peak} bytes under a limit of {memory}"
        );
        match result {
            Ok(()) => admitted = true,
            Err(ParquetError::Limit {
                kind: LimitKind::Memory,
                ..
            }) => assert!(!admitted, "{memory} bytes are refused and fewer are not"),
            Err(error) => return Err(error),
        }
    }
    assert!(admitted);
    Ok(())
}

#[test]
fn a_smaller_row_group_is_written_after_one_that_the_memory_refused() -> Result<(), ParquetError> {
    // The least memory that takes the smaller row group leaves no room for what an earlier
    // one still holds.
    let least = (0..60_000)
        .find(|&memory| {
            let mut file = Vec::new();
            ParquetWriter::new(&FIELDS, &[], limits(memory), &mut file)
                .and_then(|mut writer| group(&mut writer, &mut file, 1000))
                .is_ok()
        })
        .unwrap_or_default();
    let mut file = Vec::new();
    let mut writer = ParquetWriter::new(&FIELDS, &[], limits(least), &mut file)?;
    assert!(matches!(
        group(&mut writer, &mut file, 100_000),
        Err(ParquetError::Limit {
            kind: LimitKind::Memory,
            ..
        })
    ));
    group(&mut writer, &mut file, 1000)?;
    writer.finish(&mut file)
}

/// Writes `before` row groups, stops one more after its last column and gives it again. It
/// gives `None` where the limit refuses a step before the stop.
fn stopped_and_given_again(
    memory: usize,
    fields: &[FieldSpec<'_>],
    rows: usize,
    before: usize,
) -> Option<Result<(), ParquetError>> {
    let stop = ParquetError::MissingColumn { column: 0 };
    let mut file = Vec::new();
    let limits = WriteLimits {
        fields: fields.len(),
        ..limits(memory)
    };
    let mut writer = ParquetWriter::new(fields, &[], limits, &mut file).ok()?;
    let mut group = |end: Result<(), ParquetError>| {
        writer.row_group(&mut file, rows, |group| {
            for _ in fields {
                group.column((0..rows).map(|row| match row % 3 {
                    0 => Event::Null { depth: 0 },
                    _ => Event::Int64(7),
                }))?;
            }
            end
        })
    };
    for _ in 0..before {
        group(Ok(())).ok()?;
    }
    (group(Err(stop)) == Err(stop)).then(|| group(Ok(())))
}

#[test]
fn a_row_group_that_the_caller_stops_can_be_given_again() {
    let fields = [FieldSpec::new("n", Physical::Int64, None); 5];
    // In the last two cases the records of the row groups take a part of the memory that
    // matters.
    for (columns, rows, before, most, step) in [
        (1, 1000, 0, 40_000, 37),
        (5, 1000, 1, 40_000, 37),
        (1, 0, 0, 1_000, 1),
        (1, 9, 4, 1_000, 1),
    ] {
        let mut again = 0;
        for memory in (0..most).step_by(step) {
            let fields = &fields[..columns];
            if let Some(result) = stopped_and_given_again(memory, fields, rows, before) {
                assert_eq!(result, Ok(()), "{columns} columns in {memory} bytes");
                again += 1;
            }
        }
        assert!(again > 0);
    }
}
