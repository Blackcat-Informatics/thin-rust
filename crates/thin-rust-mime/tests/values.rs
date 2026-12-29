// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The field bodies of RFC 2045, sections 5.1 and 6.1.

#![forbid(unsafe_code)]

use thin_rust_error::ErrorValue::ByteCount;
use thin_rust_mime::{ContentType, MimeError, ValueError, transfer_encoding};
use thin_rust_testkit::error_capture::Capture;

fn parameters(body: &[u8]) -> Vec<(Vec<u8>, Vec<u8>)> {
    let Ok(parsed) = ContentType::parse(body) else {
        unreachable!("refused {}", body.escape_ascii())
    };
    parsed
        .parameters()
        .map(|parameter| (parameter.name.to_vec(), parameter.value.bytes().collect()))
        .collect()
}

#[test]
fn published_equivalent_forms_give_the_same_value() {
    // RFC 2045, section 5.1.
    let expected = vec![(b"charset".to_vec(), b"us-ascii".to_vec())];
    for body in [
        &b" text/plain; charset=us-ascii (Plain text)"[..],
        b" text/plain; charset=\"us-ascii\"",
        b"(a (b\\)) c)\r\n TEXT / Plain ;\r\n\tcharset = us-ascii",
    ] {
        assert!(ContentType::parse(body).unwrap().is("text", "plain"));
        assert_eq!(parameters(body), expected);
    }
}

#[test]
fn quoted_string_loses_its_quoting_and_folds_only() {
    assert_eq!(
        parameters(b"a/b;c=\"x\\\"y\\\\\r\n z;=\";d=\"\""),
        [
            (b"c".to_vec(), b"x\"y\\ z;=".to_vec()),
            (b"d".to_vec(), vec![]),
        ]
    );
    // A backslash quotes even a CR, which then starts no fold.
    assert_eq!(parameters(b"a/b;c=\"\\\r\"")[0].1, b"\r");
}

#[test]
fn malformed_type_is_refused_at_its_offset() {
    let unexpected = |offset| ValueError::Unexpected { offset };
    for (body, refusal) in [
        (&b""[..], unexpected(0)),
        (b"text", unexpected(4)),
        (b"text/", unexpected(5)),
        (b"text/plain charset=x", unexpected(11)),
        (b"text/plain;", unexpected(11)),
        (b"text/plain; a", unexpected(13)),
        (b"text/plain; a=b:c", unexpected(15)),
        (b"text/plain; a=b?", unexpected(15)),
        (b"text/plain; a=b\x7f", unexpected(15)),
        (b"text/plain\r\n", unexpected(10)),
        (b"a/b; c=\"\r\nx\"", unexpected(8)),
        (b"a/b (c (d)", ValueError::UnclosedComment { offset: 4 }),
        (b"a/b; c=\"d\\\"", ValueError::UnclosedString { offset: 7 }),
    ] {
        assert_eq!(ContentType::parse(body).unwrap_err(), refusal, "{body:?}");
    }
}

#[test]
fn fold_is_removed_before_a_backslash_quotes_a_byte() {
    // RFC 5322, sections 2.2.3 and 3.2.2.
    let body = b"a/b (x\\\r\n y); c=\"d\\\r\n e\"";
    assert_eq!(parameters(body), [(b"c".to_vec(), b"d e".to_vec())]);
}

#[test]
fn byte_outside_the_grammar_is_refused_in_strings_and_comments() {
    let unexpected = |offset| ValueError::Unexpected { offset };
    for (body, offset) in [
        (&b"a/b; c=\"\xe9\""[..], 8),
        (b"a/b; c=\"\\\xe9\"", 9),
        (b"a/b (\x80)", 5),
        (b"a/b; c=\"\0\"", 8),
        (b"a/b (\0)", 5),
        (b"a/b; c=\"\n\"", 8),
    ] {
        assert_eq!(ContentType::parse(body).unwrap_err(), unexpected(offset));
    }
    // A control character is obsolete text that a receiver takes.
    assert!(ContentType::parse(b"a/b; c=\"\x01\\\0\"").is_ok());
}

#[test]
fn transfer_encoding_is_one_token() {
    assert_eq!(transfer_encoding(b" (x) Base64\r\n "), Ok(&b"Base64"[..]));
    assert_eq!(
        transfer_encoding(b" base64 x"),
        Err(ValueError::Unexpected { offset: 8 })
    );
}

#[test]
fn refusals_keep_their_codes_and_fields() {
    let long = MimeError::MessageTooLong {
        length: 9,
        limit: 8,
    };
    let long = Capture::read(&long);
    assert_eq!(long.code, "mime-message-too-long");
    let sizes = (long.field("length"), long.field("limit"));
    assert!(matches!(sizes, (ByteCount(9), ByteCount(8))));
    let offset = 7;
    let mut codes = Vec::new();
    for refusal in [
        MimeError::LineTooLong { offset },
        MimeError::TooManyFields { offset },
        MimeError::TooDeep { offset },
        MimeError::InvalidField { offset },
        MimeError::UnterminatedField { offset },
        MimeError::DuplicateField { offset },
        MimeError::InvalidBoundary { offset },
        MimeError::EncodedComposite { offset },
    ] {
        let seen = Capture::read(&refusal);
        assert!(matches!(seen.field("offset"), ByteCount(7)));
        codes.push(seen.code);
    }
    for refusal in [
        ValueError::Unexpected { offset },
        ValueError::UnclosedComment { offset },
        ValueError::UnclosedString { offset },
    ] {
        codes.push(Capture::read(&refusal).code);
    }
    assert_eq!(
        codes.join(" "),
        "mime-line-too-long mime-too-many-fields mime-too-deep mime-invalid-field \
         mime-unterminated-field mime-duplicate-field mime-invalid-boundary \
         mime-encoded-composite mime-value-unexpected mime-value-unclosed-comment \
         mime-value-unclosed-string"
    );
}
