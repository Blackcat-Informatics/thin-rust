// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The code, the fields and the text of each refusal.

#![forbid(unsafe_code)]

use thin_rust_error::{ErrorValue, ErrorVisitor, StructuredError};
use thin_rust_hmac::{HkdfError, Pbkdf2Error};

/// The code and the unsigned fields of an error, in order.
#[derive(Debug, Default, PartialEq)]
struct Seen {
    code: &'static str,
    fields: Vec<(&'static str, u128)>,
}

impl<'error> ErrorVisitor<'error> for Seen {
    fn variant(&mut self, code: &'static str) {
        self.code = code;
    }

    fn value(&mut self, name: Option<&'static str>, value: ErrorValue<'error>) {
        let ErrorValue::Unsigned(number) = value else {
            unreachable!("every field is an unsigned number");
        };
        self.fields.push((name.unwrap_or_default(), number));
    }

    fn begin_list(&mut self, _: Option<&'static str>, _: usize) {}

    fn end_list(&mut self) {}

    fn begin_record(&mut self, _: Option<&'static str>, _: &'static str) {}

    fn end_record(&mut self) {}
}

#[test]
fn each_refusal_reports_its_code_its_fields_and_its_text() {
    let cases = [
        (
            Pbkdf2Error::ZeroIterations,
            Seen {
                code: "pbkdf2-zero-iterations",
                fields: vec![],
            },
            "the iteration count is zero",
        ),
        (
            Pbkdf2Error::OutputTooLong { length: usize::MAX },
            Seen {
                code: "pbkdf2-output-too-long",
                fields: vec![("length", usize::MAX as u128), ("limit", 137_438_953_440)],
            },
            &format!(
                "the output of {} bytes is longer than the limit of 137438953440",
                usize::MAX
            ),
        ),
    ];
    for (error, expected, text) in cases {
        let mut seen = Seen::default();
        error.visit(&mut seen);
        assert_eq!(seen, expected);
        assert_eq!(error.to_string(), text);
    }
    let error = HkdfError::OutputTooLong { length: 8161 };
    let mut seen = Seen::default();
    error.visit(&mut seen);
    let fields = vec![("length", 8161), ("limit", 8160)];
    assert_eq!(
        seen,
        Seen {
            code: "hkdf-output-too-long",
            fields
        }
    );
    let text = "the output of 8161 bytes is longer than the limit of 8160";
    assert_eq!(error.to_string(), text);
}
