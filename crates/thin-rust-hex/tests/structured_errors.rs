// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The codes and fields that structured inspection reports.

#![forbid(unsafe_code)]

use thin_rust_error::{ErrorValue, ErrorVisitor, StructuredError};
use thin_rust_hex::{Digest32, decode_to_slice, encode_to_slice};

/// The code and the scalar fields of one visited value, in order.
#[derive(Default)]
struct Fields {
    code: &'static str,
    seen: Vec<(&'static str, String)>,
}

impl<'error> ErrorVisitor<'error> for Fields {
    fn variant(&mut self, code: &'static str) {
        self.code = code;
    }

    fn value(&mut self, name: Option<&'static str>, value: ErrorValue<'error>) {
        let text = match value {
            ErrorValue::ByteCount(count) => format!("{count} bytes"),
            ErrorValue::Unsigned(number) => number.to_string(),
            ErrorValue::Bytes(bytes) => format!("{bytes:?}"),
            _ => "another kind".to_owned(),
        };
        self.seen.push((name.unwrap_or_default(), text));
    }

    fn begin_list(&mut self, _: Option<&'static str>, _: usize) {}

    fn end_list(&mut self) {}

    fn begin_record(&mut self, _: Option<&'static str>, _: &'static str) {}

    fn end_record(&mut self) {}
}

fn check(value: &dyn StructuredError, code: &str, fields: &[(&str, &str)]) {
    let mut found = Fields::default();
    value.visit(&mut found);
    assert_eq!(found.code, code);
    let seen: Vec<_> = found.seen.iter().map(|(n, v)| (*n, v.as_str())).collect();
    assert_eq!(seen, fields);
}

#[test]
fn each_refusal_reports_its_code_fields_and_offset() {
    check(
        &decode_to_slice("abc", &mut [0; 2]).unwrap_err(),
        "hex-odd-length",
        &[("len", "3 bytes"), ("offset", "2 bytes")],
    );
    check(
        &decode_to_slice("0g", &mut [0; 1]).unwrap_err(),
        "hex-invalid-digit",
        &[("offset", "1 bytes"), ("byte", "103")],
    );
    check(
        &encode_to_slice(&[1], &mut [0; 1]).unwrap_err(),
        "hex-output-too-short",
        &[
            ("needed", "2 bytes"),
            ("available", "1 bytes"),
            ("offset", "1 bytes"),
        ],
    );
}

#[test]
fn a_digest_reports_its_bytes() {
    let bytes = [7; 32];
    check(
        &Digest32::new(bytes),
        "digest32",
        &[("bytes", &format!("{bytes:?}"))],
    );
}
