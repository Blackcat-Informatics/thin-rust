// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The stable code and the one field of each refusal.

#![forbid(unsafe_code)]

use thin_rust_cbor::{Error, Kind};
use thin_rust_error::ErrorValue;
use thin_rust_testkit::error_capture::{Capture, Event};

#[test]
fn every_refusal_keeps_its_code_and_its_offset() {
    let cases = [
        (Kind::Truncated, "cbor-truncated"),
        (Kind::Trailing, "cbor-trailing"),
        (Kind::Additional, "cbor-additional"),
        (Kind::Simple, "cbor-simple"),
        (Kind::Chunk, "cbor-chunk"),
        (Kind::Break, "cbor-break"),
        (Kind::Utf8, "cbor-utf8"),
        (Kind::TagContent, "cbor-tag-content"),
        (Kind::Duplicate, "cbor-duplicate"),
        (Kind::NonShortest, "cbor-non-shortest"),
        (Kind::FloatWidth, "cbor-float-width"),
        (Kind::Indefinite, "cbor-indefinite"),
        (Kind::KeyOrder, "cbor-key-order"),
        (Kind::Bignum, "cbor-bignum"),
        (Kind::Order, "cbor-order"),
        (Kind::Width, "cbor-width"),
        (Kind::Input, "cbor-input"),
        (Kind::Output, "cbor-output"),
        (Kind::Depth, "cbor-depth"),
        (Kind::Work, "cbor-work"),
        (Kind::Type, "cbor-type"),
        (Kind::Range, "cbor-range"),
        (Kind::Workspace, "cbor-workspace"),
        (Kind::Allocation, "cbor-allocation"),
    ];
    for (kind, code) in cases {
        let error = Error { kind, offset: 7 };
        let capture = Capture::read(&error);
        assert_eq!(capture.code, code);
        assert!(matches!(
            capture.events[..],
            [Event::Value(Some("offset"), ErrorValue::ByteCount(7))]
        ));
        assert_eq!(error.to_string(), format!("CBOR at byte 7: {kind:?}"));
    }
}
