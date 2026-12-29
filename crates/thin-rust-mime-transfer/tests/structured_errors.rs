// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The stable codes, fields and source of each encoded word refusal.

#![forbid(unsafe_code)]

use core::error::Error;

use thin_rust_base64::Base64Error;
use thin_rust_error::ErrorValue::{ByteCount, Unsigned};
use thin_rust_mime_transfer::WordError;
use thin_rust_testkit::error_capture::Capture;

#[test]
fn each_refusal_with_an_offset_reports_it_under_its_code() {
    let offset = 6;
    let cause = Base64Error::IncompleteGroup { offset: 2 };
    let codes = [
        WordError::InvalidCharset { offset },
        WordError::InvalidEncoding { offset },
        WordError::EmptyText { offset },
        WordError::InvalidText { offset, byte: 1 },
        WordError::InvalidEscape { offset },
        WordError::Base64 { offset, cause },
    ]
    .map(|refusal| {
        let seen = Capture::read(&refusal);
        assert!(matches!(seen.field("offset"), ByteCount(6)));
        seen.code
    });
    assert_eq!(
        codes,
        [
            "encoded-word-invalid-charset",
            "encoded-word-invalid-encoding",
            "encoded-word-empty-text",
            "encoded-word-invalid-text",
            "encoded-word-invalid-escape",
            "encoded-word-base64",
        ]
    );
}

#[test]
fn each_refusal_without_an_offset_reports_its_lengths() {
    let malformed = Capture::read(&WordError::NotAnEncodedWord);
    assert_eq!(malformed.code, "encoded-word-malformed");
    let long = Capture::read(&WordError::TooLong { length: 76 });
    assert_eq!(long.code, "encoded-word-too-long");
    assert!(matches!(long.field("length"), ByteCount(76)));
    let refusal = WordError::OutputTooShort {
        needed: 8,
        available: 7,
    };
    let short = Capture::read(&refusal);
    assert_eq!(short.code, "encoded-word-output-too-short");
    let lengths = (short.field("needed"), short.field("available"));
    assert!(matches!(lengths, (ByteCount(8), ByteCount(7))));
}

#[test]
fn text_byte_and_base64_cause_are_reported() {
    let refusal = WordError::InvalidText {
        offset: 6,
        byte: b'?',
    };
    assert!(matches!(
        Capture::read(&refusal).field("byte"),
        Unsigned(0x3f)
    ));
    let cause = Base64Error::IncompleteGroup { offset: 2 };
    let refusal = WordError::Base64 { offset: 8, cause };
    let seen = Capture::read(&refusal);
    assert_eq!(seen.child("cause").code, "base64-incomplete-group");
    let source = refusal.source().and_then(|source| source.downcast_ref());
    assert_eq!(source, Some(&cause));
}
