// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The codes and fields that structured inspection reports.

#![forbid(unsafe_code)]

use thin_rust_blake3::{
    BatchError, Hash, MAX_BATCH_MESSAGE, RecordHasher, UpdateError, hash_batch,
};
use thin_rust_error::{ErrorValue, ErrorVisitor, StructuredError};

/// The code and the fields of one visited value, in order.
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
            ErrorValue::Unsigned(number) => number.to_string(),
            ErrorValue::Cause(cause) => {
                let mut inner = Self::default();
                cause.visit(&mut inner);
                inner.code.to_owned()
            }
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
    let mut lines = vec![found.code.to_owned()];
    lines.extend(
        found
            .seen
            .iter()
            .map(|(name, value)| format!("{name}={value}")),
    );
    let mut expected = vec![code.to_owned()];
    expected.extend(fields.iter().map(|(name, value)| format!("{name}={value}")));
    assert_eq!(lines, expected);
}

#[test]
fn each_refusal_reports_its_code_and_fields() {
    let mut out = [Hash::ZERO; 2];
    check(
        &hash_batch(&[b"a"], &mut out).expect_err("two slots for one message"),
        "blake3-batch-output-count",
        &[("messages", "1"), ("slots", "2")],
    );
    let long = [0; MAX_BATCH_MESSAGE + 1];
    let refused = hash_batch(&[b"a", &long], &mut out).expect_err("too long");
    check(
        &refused,
        "blake3-batch-message-length",
        &[("index", "1"), ("bytes", "4097")],
    );
    let stopped = RecordHasher::new()
        .try_update(b"a", |_| Err(refused))
        .expect_err("the checkpoint refuses");
    check(
        &stopped,
        "blake3-progress",
        &[("cause", "blake3-batch-message-length")],
    );
    check(
        &UpdateError::<BatchError>::LengthOverflow {
            before: 5,
            added: 7,
        },
        "blake3-length-overflow",
        &[("before", "5"), ("added", "7")],
    );
}
