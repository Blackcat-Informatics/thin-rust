// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The stable codes, fields and offsets of each refusal.

#![forbid(unsafe_code)]

use thin_rust_error::ErrorValue;
use thin_rust_testkit::error_capture::{Capture, Event};
use thin_rust_time::{Field, TimeError};

#[test]
fn codes_fields_and_offsets_are_stable() {
    let offset = 7;
    let field = Field::OffsetHour;
    for (error, expected) in [
        (TimeError::Malformed { offset }, "time-malformed offset=7"),
        (
            TimeError::MissingOffset { offset },
            "time-missing-offset offset=7",
        ),
        (
            TimeError::FractionTooLong { offset },
            "time-fraction-too-long offset=7",
        ),
        (
            TimeError::SeparatorRefused { offset },
            "time-separator-refused offset=7",
        ),
        (
            TimeError::LeapSecondRefused { offset },
            "time-leap-second-refused offset=7",
        ),
        (
            TimeError::OutOfRange { offset, field },
            "time-out-of-range offset=7 field=offset-hour",
        ),
        (
            TimeError::OutputTooShort {
                needed: 20,
                available: 7,
            },
            "time-output-too-short needed=20 available=7",
        ),
        (TimeError::InstantOutOfRange, "time-instant-out-of-range"),
        (TimeError::NanosOutOfRange, "time-nanos-out-of-range"),
    ] {
        assert_eq!(summary(&error), expected);
        assert_eq!(error.offset().is_some(), expected.contains(" offset=7"));
    }
}

/// The code, then each field as `name=value`.
fn summary(error: &TimeError) -> String {
    let capture = Capture::read(error);
    let mut parts = vec![String::from(capture.code)];
    parts.extend(capture.events.iter().map(|event| match event {
        Event::Value(Some(name), ErrorValue::ByteCount(count)) => format!("{name}={count}"),
        Event::Value(Some(name), ErrorValue::Code(code)) => format!("{name}={code}"),
        other => format!("{other:?}"),
    }));
    parts.join(" ")
}
