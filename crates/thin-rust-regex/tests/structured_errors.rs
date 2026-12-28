// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The codes, fields and texts of the refusals.

#![forbid(unsafe_code)]

use thin_rust_error::ErrorValue;
use thin_rust_regex::{Error, MatchLimit, MatchLimits, Regex, RegexBuilder, ReplaceError};
use thin_rust_testkit::error_capture::Capture;

#[test]
fn each_refusal_reports_its_code_and_fields() {
    let syntax = Regex::new("é)").unwrap_err();
    let capture = Capture::read(&syntax);
    assert_eq!(capture.code, "regex-syntax");
    assert!(matches!(capture.field("offset"), ErrorValue::ByteCount(2)));
    assert!(matches!(
        capture.field("reason"),
        ErrorValue::Code("unexpected closing parenthesis")
    ));
    assert_eq!(
        syntax.to_string(),
        "regular expression at byte 2: unexpected closing parenthesis"
    );

    let size = RegexBuilder::new("a|bc").size_limit(9).build().unwrap_err();
    assert_eq!(size, Error::CompiledTooBig(9));
    let capture = Capture::read(&size);
    assert_eq!(capture.code, "regex-compiled-too-big");
    assert!(matches!(capture.field("limit"), ErrorValue::ByteCount(9)));

    let mut limits = MatchLimits {
        steps: 7,
        states: 0,
    };
    let refused = Regex::new("a")
        .unwrap()
        .try_is_match("a", &mut limits)
        .unwrap_err();
    let capture = Capture::read(&refused);
    assert_eq!(capture.code, "regex-match-limit");
    for (field, value) in [
        ("steps", 7),
        ("requested", 1),
        ("active_states", 1),
        ("maximum_states", 0),
    ] {
        assert!(
            matches!(capture.field(field), ErrorValue::Unsigned(found) if found == value),
            "{field}"
        );
    }
}

#[test]
fn replacement_errors_distinguish_work_output_and_storage() {
    use core::error::Error as _;
    use std::collections::TryReserveError;

    let regex = Regex::new("a").unwrap();
    let mut out = String::new();
    let mut limits = MatchLimits::default();
    let refused = regex
        .try_replace_all_into("a", "é", &mut out, 1, &mut limits)
        .unwrap_err();
    let capture = Capture::read(&refused);
    assert_eq!(capture.code, "regex-replace-output");
    assert!(matches!(capture.field("limit"), ErrorValue::ByteCount(1)));
    assert!(matches!(capture.field("needed"), ErrorValue::ByteCount(2)));
    assert!(refused.source().is_none());

    limits.steps = 0;
    let refused = regex
        .try_replace_all_into("a", "é", &mut out, 2, &mut limits)
        .unwrap_err();
    let capture = Capture::read(&refused);
    assert_eq!(capture.code, "regex-replace-match");
    assert!(matches!(capture.field("cause"), ErrorValue::Cause(cause)
        if Capture::read(cause).code == "regex-match-limit"));
    assert!(refused.source().unwrap().is::<MatchLimit>());

    let source = out.try_reserve(usize::MAX).unwrap_err();
    let refused = ReplaceError::Allocation {
        additional: usize::MAX,
        source,
    };
    let capture = Capture::read(&refused);
    assert_eq!(capture.code, "regex-replace-allocation");
    assert!(
        matches!(capture.field("additional"), ErrorValue::ByteCount(n) if n == usize::MAX as u128)
    );
    assert!(matches!(
        capture.field("cause"),
        ErrorValue::Code("std-try-reserve")
    ));
    assert!(refused.source().unwrap().is::<TryReserveError>());
}
