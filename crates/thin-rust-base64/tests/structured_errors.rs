// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The stable codes and field names of each refusal.

#![forbid(unsafe_code)]

use thin_rust_base64::Base64Error;
use thin_rust_error::{ErrorValue, ErrorVisitor, StructuredError};

#[derive(Default)]
struct Seen(String);

impl<'error> ErrorVisitor<'error> for Seen {
    fn variant(&mut self, code: &'static str) {
        self.0.push_str(code);
        self.0.push(':');
    }

    fn value(&mut self, name: Option<&'static str>, _: ErrorValue<'error>) {
        self.0.push(' ');
        self.0.push_str(name.unwrap_or("?"));
    }

    fn begin_list(&mut self, _: Option<&'static str>, _: usize) {
        unreachable!("no refusal holds a list")
    }

    fn end_list(&mut self) {}

    fn begin_record(&mut self, _: Option<&'static str>, _: &'static str) {
        unreachable!("no refusal holds a record")
    }

    fn end_record(&mut self) {}
}

#[test]
fn every_refusal_keeps_its_code_and_fields() {
    let offset = 1;
    let cases = [
        (
            Base64Error::LengthOverflow,
            "base64-length-overflow: offset",
        ),
        (
            Base64Error::InvalidByte { offset, byte: 0 },
            "base64-invalid-byte: offset byte",
        ),
        (
            Base64Error::MisplacedPadding { offset },
            "base64-misplaced-padding: offset",
        ),
        (
            Base64Error::NonzeroUnusedBits { offset },
            "base64-nonzero-unused-bits: offset",
        ),
        (
            Base64Error::TrailingData { offset },
            "base64-trailing-data: offset",
        ),
        (
            Base64Error::IncompleteGroup { offset },
            "base64-incomplete-group: offset",
        ),
        (
            Base64Error::OutputTooShort {
                needed: 2,
                available: 1,
            },
            "base64-output-too-short: needed available offset",
        ),
    ];
    for (error, expected) in cases {
        let mut seen = Seen::default();
        error.visit(&mut seen);
        assert_eq!(seen.0, expected);
    }
}
