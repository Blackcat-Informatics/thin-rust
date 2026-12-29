// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Base64 bodies at the line and character rules of RFC 2045, section 6.8.

#![forbid(unsafe_code)]

use thin_rust_base64::Base64Error;
use thin_rust_mime_transfer::{
    Foreign, MAX_BODY_LINE, base64_body_decoded_len, base64_body_encoded_len, decode_base64_body,
    encode_base64_body,
};

fn encode(bytes: &[u8]) -> Vec<u8> {
    let Some(len) = base64_body_encoded_len(bytes.len()) else {
        unreachable!("a test input is short")
    };
    let mut out = vec![0; len];
    assert_eq!(encode_base64_body(bytes, &mut out), Ok(out.len()));
    out
}

fn decode(text: &[u8], foreign: Foreign) -> Result<Vec<u8>, Base64Error> {
    let mut out = vec![0; base64_body_decoded_len(text, foreign)?];
    assert_eq!(decode_base64_body(text, foreign, &mut out), Ok(out.len()));
    Ok(out)
}

#[test]
fn lines_break_after_76_characters_and_the_last_line_has_no_break() {
    assert_eq!(encode(b""), b"");
    assert_eq!(encode(&[0; 57]), b"A".repeat(MAX_BODY_LINE));
    let mut expected = b"A".repeat(MAX_BODY_LINE);
    expected.extend_from_slice(b"\r\nAA==");
    assert_eq!(encode(&[0; 58]), expected);
}

#[test]
fn bodies_round_trip_across_line_and_piece_boundaries() {
    let bytes: Vec<u8> = (0..=255).cycle().take(400).collect();
    for len in [0, 1, 2, 3, 56, 57, 58, 114, 115, 400] {
        let text = encode(&bytes[..len]);
        for foreign in [Foreign::Ignore, Foreign::Refuse] {
            assert_eq!(decode(&text, foreign).unwrap(), &bytes[..len]);
        }
    }
}

#[test]
fn foreign_character_is_ignored_or_refused_as_the_caller_says() {
    let text = b"Zm\xff9v\r\n!Ym-Fy";
    assert_eq!(decode(text, Foreign::Ignore).unwrap(), b"foobar");
    assert_eq!(
        decode(text, Foreign::Refuse),
        Err(Base64Error::InvalidByte {
            offset: 2,
            byte: 0xff
        })
    );
}

#[test]
fn refusal_offsets_count_the_ignored_characters() {
    let refusal = |text: &[u8]| decode(text, Foreign::Ignore).unwrap_err();
    assert_eq!(
        refusal(b"!Zg==!Zg"),
        Base64Error::TrailingData { offset: 6 }
    );
    assert_eq!(
        refusal(b"!Z!="),
        Base64Error::MisplacedPadding { offset: 3 }
    );
    // The character with unused bits stands in an earlier run than the padding.
    assert_eq!(
        refusal(b"!Z!h!=="),
        Base64Error::NonzeroUnusedBits { offset: 3 }
    );
    assert_eq!(refusal(b"Zg!"), Base64Error::IncompleteGroup { offset: 3 });
}

#[test]
fn short_output_reports_the_full_length_and_writes_nothing() {
    let mut out = [b'.'; 5];
    let short = |needed| {
        Err(Base64Error::OutputTooShort {
            needed,
            available: 5,
        })
    };
    assert_eq!(encode_base64_body(&[0; 58], &mut out), short(82));
    for foreign in [Foreign::Ignore, Foreign::Refuse] {
        assert_eq!(decode_base64_body(b"Zm9vYmFy", foreign, &mut out), short(6));
    }
    assert_eq!(out, [b'.'; 5]);
}

#[test]
fn length_that_does_not_fit_is_none() {
    assert_eq!(base64_body_encoded_len(usize::MAX), None);
    assert_eq!(base64_body_encoded_len(usize::MAX / 4 * 3), None);
}
