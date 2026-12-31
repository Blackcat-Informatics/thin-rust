// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The stable codes and field names of each refusal.

#![forbid(unsafe_code)]

use thin_rust_testkit::error_capture::{Capture, Event};
use thin_rust_x509::CertificateError;

/// Each refusal with its code and the names of its fields.
const CASES: [(CertificateError, &str); 22] = [
    (
        CertificateError::TooLong {
            length: 2,
            limit: 1,
        },
        "x509-too-long: length limit",
    ),
    (
        CertificateError::Truncated { offset: 1 },
        "x509-truncated: offset",
    ),
    (
        CertificateError::Malformed { offset: 1 },
        "x509-malformed: offset",
    ),
    (
        CertificateError::UnexpectedTag {
            offset: 1,
            expected: 2,
            found: 3,
        },
        "x509-unexpected-tag: offset expected found",
    ),
    (
        CertificateError::Trailing { offset: 1 },
        "x509-trailing: offset",
    ),
    (
        CertificateError::NonMinimalInteger { offset: 1 },
        "x509-non-minimal-integer: offset",
    ),
    (
        CertificateError::NegativeSerial { offset: 1 },
        "x509-negative-serial: offset",
    ),
    (
        CertificateError::SerialTooLong {
            offset: 1,
            length: 21,
        },
        "x509-serial-too-long: offset length",
    ),
    (
        CertificateError::UnsupportedVersion {
            offset: 1,
            version: 1,
        },
        "x509-unsupported-version: offset version",
    ),
    (
        CertificateError::AlgorithmMismatch { offset: 1 },
        "x509-algorithm-mismatch: offset",
    ),
    (
        CertificateError::UnsupportedSignatureAlgorithm { offset: 1 },
        "x509-unsupported-signature-algorithm: offset",
    ),
    (
        CertificateError::UnsupportedPublicKey { offset: 1 },
        "x509-unsupported-public-key: offset",
    ),
    (
        CertificateError::UnsupportedCurve { offset: 1 },
        "x509-unsupported-curve: offset",
    ),
    (
        CertificateError::UnusedBits { offset: 1 },
        "x509-unused-bits: offset",
    ),
    (
        CertificateError::UnsupportedField { offset: 1 },
        "x509-unsupported-field: offset",
    ),
    (
        CertificateError::InvalidBoolean { offset: 1 },
        "x509-invalid-boolean: offset",
    ),
    (
        CertificateError::TooManyExtensions { offset: 1 },
        "x509-too-many-extensions: offset",
    ),
    (
        CertificateError::DuplicateExtension { offset: 1 },
        "x509-duplicate-extension: offset",
    ),
    (
        CertificateError::UnknownCriticalExtension { offset: 1 },
        "x509-unknown-critical-extension: offset",
    ),
    (
        CertificateError::InvalidString { offset: 1 },
        "x509-invalid-string: offset",
    ),
    (
        CertificateError::UnsupportedString { offset: 1 },
        "x509-unsupported-string: offset",
    ),
    (
        CertificateError::InvalidTime { offset: 1 },
        "x509-invalid-time: offset",
    ),
];

#[test]
fn every_refusal_keeps_its_code_and_fields() {
    for (error, expected) in CASES {
        let capture = Capture::read(&error);
        let mut seen = format!("{}:", capture.code);
        for event in &capture.events {
            let Event::Value(Some(name), _) = event else {
                unreachable!("every field of a refusal is a named value")
            };
            seen.push(' ');
            seen.push_str(name);
        }
        assert_eq!(seen, expected);
    }
}
