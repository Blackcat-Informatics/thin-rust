// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Reads nested columns of a file that holds lists, groups and a map, and writes the lists to
//! a file of their own.

#![forbid(unsafe_code)]

use thin_rust_parquet::{
    Event, FieldSpec, Limits, ParquetError, ParquetFile, ParquetWriter, Physical, TypeSpec,
    WriteLimits,
};

const FILE: &[u8] = &include!("../tests/fixtures/nested.rs");

const LIMITS: Limits = Limits {
    input_bytes: 1 << 16,
    decoded_bytes: 1 << 16,
    memory_bytes: 1 << 16,
    depth: 8,
    fields: 64,
    rows: 1_000,
    cells: 10_000,
    text_bytes: 1 << 16,
    work: 100_000,
};

const WRITE_LIMITS: WriteLimits = WriteLimits {
    output_bytes: 1 << 16,
    memory_bytes: 1 << 16,
    depth: 8,
    fields: 64,
    rows: 1_000,
    cells: 10_000,
    text_bytes: 1 << 16,
    work: 100_000,
};

/// Writes the first column of `file`, which holds lists of numbers, to a file of its own.
fn lists(file: &mut ParquetFile<'_>) -> Result<Vec<u8>, ParquetError> {
    let number = FieldSpec::new("element", Physical::Int32, None);
    let fields = [FieldSpec::nested("numbers", TypeSpec::List(&number))];
    let mut output = Vec::new();
    let mut writer = ParquetWriter::new(&fields, &[], WRITE_LIMITS, &mut output)?;
    let rows = usize::try_from(file.rows()).unwrap_or(usize::MAX);
    let parts: Vec<_> = file.column(0, 0)?.collect::<Result<_, _>>()?;
    writer.row_group(&mut output, rows, |group| group.column(parts))?;
    writer.finish(&mut output)?;
    Ok(output)
}

fn main() -> Result<(), ParquetError> {
    let mut file = ParquetFile::open(FILE, LIMITS)?;
    for column in 0..file.columns() {
        for group in 0..file.row_groups() {
            let mut values = 0;
            for event in file.column(group, column)? {
                if !matches!(event?, Event::Open | Event::Close | Event::Null { .. }) {
                    values += 1;
                }
            }
            assert!(values > 0, "column {column}");
        }
    }
    let output = lists(&mut file)?;
    let mut copy = ParquetFile::open(&output, LIMITS)?;
    let numbers = copy.column(0, 0)?.collect::<Result<Vec<_>, _>>()?;
    let source = file.column(0, 0)?.collect::<Result<Vec<_>, _>>()?;
    assert_eq!(numbers, source);
    Ok(())
}
