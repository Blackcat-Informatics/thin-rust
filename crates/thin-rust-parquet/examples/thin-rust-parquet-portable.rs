// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Reads nested columns of a file that holds lists, groups and a map.

#![forbid(unsafe_code)]

use thin_rust_parquet::{Event, Limits, ParquetError, ParquetFile};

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
    Ok(())
}
