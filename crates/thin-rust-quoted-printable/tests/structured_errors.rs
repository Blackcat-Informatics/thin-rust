// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The stable codes and fields of each refusal.

#![forbid(unsafe_code)]

use thin_rust_error::ErrorValue::{ByteCount, Unsigned};
use thin_rust_quoted_printable::QuotedPrintableError as Refusal;
use thin_rust_testkit::error_capture::Capture;

#[test]
fn every_refusal_keeps_its_code_and_fields() {
    let short = Refusal::OutputTooShort {
        needed: 9,
        available: 4,
    };
    let byte = Refusal::InvalidByte {
        offset: 3,
        byte: 0x7f,
    };
    let short = Capture::read(&short);
    assert_eq!(short.code, "quoted-printable-output-too-short");
    assert!(matches!(short.field("needed"), ByteCount(9)));
    assert!(matches!(short.field("available"), ByteCount(4)));
    let byte = Capture::read(&byte);
    assert_eq!(byte.code, "quoted-printable-invalid-byte");
    assert!(matches!(byte.field("offset"), ByteCount(3)));
    assert!(matches!(byte.field("byte"), Unsigned(0x7f)));

    for (refusal, code) in [
        (
            Refusal::InvalidEscape { offset: 5 },
            "quoted-printable-invalid-escape",
        ),
        (
            Refusal::TruncatedEscape { offset: 5 },
            "quoted-printable-truncated-escape",
        ),
        (
            Refusal::InvalidLineEnding { offset: 5 },
            "quoted-printable-invalid-line-ending",
        ),
    ] {
        let seen = Capture::read(&refusal);
        assert_eq!(seen.code, code);
        assert!(matches!(seen.field("offset"), ByteCount(5)));
    }
    let overflow = Capture::read(&Refusal::LengthOverflow);
    assert_eq!(overflow.code, "quoted-printable-length-overflow");
    assert!(overflow.events.is_empty());
}
