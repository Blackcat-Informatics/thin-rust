// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The events of a structured error, read without rendering it.

#![forbid(unsafe_code)]
#![expect(clippy::panic, reason = "a case fails by a panic")]

#[cfg(not(target_arch = "wasm32"))]
mod support;

use thin_rust_error::{ErrorValue, ErrorVisitor, StructuredError};
use thin_rust_testkit::error_capture::{CallerRefusal, Capture, Event};

/// Reports one of each compound form: a cause, an inline record and a list
/// whose entries are an inline record and a borrowed one.
struct Compound(CallerRefusal);

impl StructuredError for Compound {
    fn visit<'error>(&'error self, visitor: &mut dyn ErrorVisitor<'error>) {
        visitor.variant("compound");
        visitor.value(Some("cause"), ErrorValue::Cause(&self.0));
        visitor.begin_record(Some("place"), "point");
        visitor.value(Some("x"), ErrorValue::Unsigned(1));
        visitor.end_record();
        visitor.begin_list(Some("entries"), 2);
        visitor.begin_record(None, "point");
        visitor.value(Some("x"), ErrorValue::Unsigned(2));
        visitor.end_record();
        visitor.value(None, ErrorValue::Record(&self.0));
        visitor.end_list();
        visitor.value(Some("x"), ErrorValue::Unsigned(3));
    }
}

fn unsigned(capture: &Capture<'_>, name: &str) -> u128 {
    match capture.field(name) {
        ErrorValue::Unsigned(value) => value,
        other => panic!("{name} is {other:?}"),
    }
}

fn compound_fields_keep_their_code_and_their_own_fields() {
    let error = Compound(CallerRefusal { limit: u128::MAX });
    let capture = Capture::read(&error);
    assert_eq!(capture.code, "compound");
    assert_eq!(
        unsigned(&capture, "x"),
        3,
        "a nested field does not hide the root's"
    );

    let cause = capture.child("cause");
    assert_eq!(cause.code, "caller-refused");
    assert_eq!(unsigned(&cause, "limit"), u128::MAX);
    let place = capture.child("place");
    assert_eq!((place.code, unsigned(&place, "x")), ("point", 1));

    let entries = capture.records("entries");
    let codes: Vec<&str> = entries.iter().map(|entry| entry.code).collect();
    assert_eq!(codes, ["point", "caller-refused"]);
    assert_eq!(unsigned(&entries[0], "x"), 2);

    let view = capture.view();
    assert!(matches!(
        view.child("place").field("x"),
        ErrorValue::Unsigned(1)
    ));
    let mut entries = view.records("entries");
    let Some(first) = entries.next() else {
        panic!("missing inline record")
    };
    assert!(matches!(first.events, std::borrow::Cow::Borrowed(_)));
    assert!(matches!(first.field("x"), ErrorValue::Unsigned(2)));
    let Some(last) = entries.next() else {
        panic!("missing referenced record")
    };
    assert!(matches!(
        last.field("limit"),
        ErrorValue::Unsigned(u128::MAX)
    ));
    assert!(entries.next().is_none());
}

fn a_given_buffer_is_emptied_and_used() {
    let error = CallerRefusal { limit: 7 };
    let mut buffer = Vec::with_capacity(16);
    buffer.push(Event::EndList);
    let start = buffer.as_ptr();
    let capture = Capture::read_with_buffer(&error, buffer);
    assert_eq!(capture.events.len(), 1);
    assert_eq!(capture.events.as_ptr(), start);
}

#[cfg(not(target_arch = "wasm32"))]
fn a_missing_field_is_a_failure() {
    let text = support::panic_text(|| {
        let _ = Capture::read(&CallerRefusal { limit: 7 }).field("absent");
    });
    assert!(
        text.contains("the expected structured field is missing"),
        "{text}"
    );
}

thin_rust_testkit::harness_main!(
    compound_fields_keep_their_code_and_their_own_fields,
    a_given_buffer_is_emptied_and_used,
    #[cfg(not(target_arch = "wasm32"))]
    a_missing_field_is_a_failure,
);
