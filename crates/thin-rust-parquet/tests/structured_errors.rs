// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The stable code and field names of each refusal.

#![forbid(unsafe_code)]

use thin_rust_allocation::StorageError;
use thin_rust_parquet::{LimitKind, ParquetError};
use thin_rust_testkit::error_capture::{Capture, Event};

/// Every refusal that has no cause, with its code and the names of its fields.
const REFUSALS: [(ParquetError, &str); 20] = [
    (
        ParquetError::WrongName {
            field: 1,
            name: "element",
        },
        "parquet-wrong-name: field name",
    ),
    (
        ParquetError::WrongValue {
            column: 1,
            event: 2,
        },
        "parquet-wrong-value: column event",
    ),
    (
        ParquetError::WrongRows { column: 1, rows: 2 },
        "parquet-wrong-rows: column rows",
    ),
    (
        ParquetError::InconsistentColumn { column: 1 },
        "parquet-inconsistent-column: column",
    ),
    (
        ParquetError::MissingColumn { column: 1 },
        "parquet-missing-column: column",
    ),
    (
        ParquetError::Limit {
            kind: LimitKind::Rows,
            limit: 1,
            offset: 2,
        },
        "parquet-limit: kind limit offset",
    ),
    (
        ParquetError::NotParquet { offset: 1 },
        "parquet-not-parquet: offset",
    ),
    (
        ParquetError::Truncated { offset: 1 },
        "parquet-truncated: offset",
    ),
    (
        ParquetError::Encrypted { offset: 1 },
        "parquet-encrypted: offset",
    ),
    (
        ParquetError::MalformedMetadata { offset: 1 },
        "parquet-malformed-metadata: offset",
    ),
    (
        ParquetError::InvalidText { offset: 1 },
        "parquet-invalid-text: offset",
    ),
    (
        ParquetError::UnknownType { field: 1 },
        "parquet-unknown-type: field",
    ),
    (
        ParquetError::InvalidType { field: 1 },
        "parquet-invalid-type: field",
    ),
    (
        ParquetError::ExternalData { offset: 1 },
        "parquet-external-data: offset",
    ),
    (
        ParquetError::InvalidArrowSchema { offset: 1 },
        "parquet-invalid-arrow-schema: offset",
    ),
    (
        ParquetError::NoColumn {
            group: 1,
            column: 2,
        },
        "parquet-no-column: group column",
    ),
    (
        ParquetError::UnsupportedCompression {
            column: 1,
            codec: 6,
        },
        "parquet-unsupported-compression: column codec",
    ),
    (
        ParquetError::UnsupportedEncoding {
            column: 1,
            encoding: 5,
        },
        "parquet-unsupported-encoding: column encoding",
    ),
    (
        ParquetError::UnsupportedPage { offset: 1, kind: 2 },
        "parquet-unsupported-page: offset kind",
    ),
    (
        ParquetError::InvalidPage { offset: 1 },
        "parquet-invalid-page: offset",
    ),
];

#[test]
fn every_refusal_keeps_its_code_and_fields() {
    for (refusal, expected) in &REFUSALS {
        let Capture { code, events, .. } = Capture::read(refusal);
        let mut line = format!("{code}:");
        for event in &events {
            if let Event::Value(Some(name), _) = event {
                line.push(' ');
                line.push_str(name);
            }
        }
        assert_eq!(line.trim_end(), *expected);
    }
}

#[test]
fn a_refused_reservation_keeps_its_cause() {
    let error = ParquetError::Storage {
        error: StorageError::AllocationFailed,
    };
    assert_eq!(Capture::read(&error).code, "parquet-storage");
    let source = core::error::Error::source(&error);
    assert_eq!(
        source.and_then(|source| source.downcast_ref()),
        Some(&StorageError::AllocationFailed)
    );
}
