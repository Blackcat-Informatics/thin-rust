// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The stable codes and field names of each refusal.

#![forbid(unsafe_code)]

use thin_rust_json_pointer::PointerError;
use thin_rust_testkit::error_capture::{Capture, Event};

#[test]
fn every_refusal_keeps_its_code_and_fields() {
    let cases = [
        (
            PointerError::MissingSlash { offset: 0 },
            "json-pointer-missing-slash: offset",
        ),
        (
            PointerError::InvalidEscape {
                offset: 2,
                byte: b'2',
            },
            "json-pointer-invalid-escape: offset byte",
        ),
        (
            PointerError::OutputTooShort {
                needed: 2,
                available: 1,
            },
            "json-pointer-output-too-short: needed available offset",
        ),
        (
            PointerError::LengthOverflow,
            "json-pointer-length-overflow: offset",
        ),
    ];
    for (error, expected) in cases {
        let capture = Capture::read(&error);
        let fields: Vec<&str> = capture
            .events
            .iter()
            .filter_map(|event| match event {
                Event::Value(Some(name), _) => Some(*name),
                _ => None,
            })
            .collect();
        let (code, names) = expected.split_once(':').expect("code and fields");
        assert_eq!(capture.code, code);
        assert_eq!(fields, names.split_whitespace().collect::<Vec<_>>());
    }
}
