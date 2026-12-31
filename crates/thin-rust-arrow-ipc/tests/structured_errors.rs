// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The stable codes and field names of each refusal.

#![forbid(unsafe_code)]

use thin_rust_allocation::StorageError;
use thin_rust_arrow_ipc::{ArrayFault, ArrowError, LimitKind};
use thin_rust_testkit::error_capture::{Capture, Event};

/// Every refusal that has no cause.
const REFUSALS: [ArrowError; 28] = [
    ArrowError::Limit {
        kind: LimitKind::Rows,
        limit: 1,
        offset: 2,
    },
    ArrowError::Truncated { offset: 1 },
    ArrowError::MissingEnd { offset: 1 },
    ArrowError::Trailing { offset: 1 },
    ArrowError::FileFormat,
    ArrowError::MissingContinuation { offset: 1 },
    ArrowError::Misaligned { offset: 1 },
    ArrowError::MalformedMetadata { offset: 1 },
    ArrowError::InvalidText { offset: 1 },
    ArrowError::UnexpectedMessage { offset: 1, kind: 2 },
    ArrowError::UnsupportedVersion {
        offset: 1,
        version: 0,
    },
    ArrowError::UnsupportedByteOrder { offset: 1 },
    ArrowError::UnsupportedFeature {
        offset: 1,
        feature: 4,
    },
    ArrowError::UnsupportedCompression {
        offset: 1,
        codec: 1,
    },
    ArrowError::UnknownType { field: 1, kind: 27 },
    ArrowError::InvalidType { field: 1 },
    ArrowError::UnsupportedType { field: 1 },
    ArrowError::UnsupportedDictionary { field: 1 },
    ArrowError::ArrayCount {
        offset: 1,
        expected: 2,
        found: 3,
    },
    ArrowError::BufferCount {
        offset: 1,
        expected: 2,
        found: 3,
    },
    ArrowError::InvalidArray {
        field: 1,
        fault: ArrayFault::Offsets,
        offset: 2,
    },
    ArrowError::WrongValues { field: 1 },
    ArrowError::SlotCount {
        field: 1,
        expected: 2,
    },
    ArrowError::NullSlot { field: 1, slot: 2 },
    ArrowError::ValueLength {
        field: 1,
        slot: 2,
        expected: 3,
        found: 4,
    },
    ArrowError::OffsetRange { field: 1, slot: 2 },
    ArrowError::MissingArray { field: 1 },
    ArrowError::ExtraArray { fields: 1 },
];

/// The code and the field names of each one, in the same order.
const NAMES: &str = "\
arrow-limit: kind limit offset
arrow-truncated: offset
arrow-missing-end: offset
arrow-trailing: offset
arrow-file-format:
arrow-missing-continuation: offset
arrow-misaligned: offset
arrow-malformed-metadata: offset
arrow-invalid-text: offset
arrow-unexpected-message: offset kind
arrow-unsupported-version: offset version
arrow-unsupported-byte-order: offset
arrow-unsupported-feature: offset feature
arrow-unsupported-compression: offset codec
arrow-unknown-type: field kind
arrow-invalid-type: field
arrow-unsupported-type: field
arrow-unsupported-dictionary: field
arrow-array-count: offset expected found
arrow-buffer-count: offset expected found
arrow-invalid-array: field fault offset
arrow-wrong-values: field
arrow-slot-count: field expected
arrow-null-slot: field slot
arrow-value-length: field slot expected found
arrow-offset-range: field slot
arrow-missing-array: field
arrow-extra-array: fields
";

#[test]
fn every_refusal_keeps_its_code_and_fields() {
    let lines = REFUSALS.iter().map(|refusal| {
        let Capture { code, events, .. } = Capture::read(refusal);
        let fields = events.iter().filter_map(|event| match event {
            Event::Value(name, _) => name.as_ref().map(|name| format!(" {name}")),
            _ => None,
        });
        format!("{code}:{}\n", fields.collect::<String>())
    });
    assert_eq!(lines.collect::<String>(), NAMES);
}

#[test]
fn a_refused_reservation_keeps_its_cause() {
    let error = ArrowError::Storage {
        error: StorageError::AllocationFailed,
    };
    assert_eq!(Capture::read(&error).code, "arrow-storage");
    let source = core::error::Error::source(&error);
    assert_eq!(
        source.and_then(|source| source.downcast_ref()),
        Some(&StorageError::AllocationFailed)
    );
}
