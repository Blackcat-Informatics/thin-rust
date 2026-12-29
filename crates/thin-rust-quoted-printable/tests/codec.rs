// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Behaviour of the quoted-printable body codec at the rules of RFC 2045.

#![forbid(unsafe_code)]

use thin_rust_quoted_printable::{
    Content, MAX_LINE, QuotedPrintableError, decode_to_slice, decoded_len, encode_to_slice,
    encoded_len,
};

fn encode_as(content: Content, input: &[u8]) -> Vec<u8> {
    let Some(len) = encoded_len(input, content) else {
        unreachable!("a test input is short")
    };
    let mut out = vec![0; len];
    assert_eq!(encode_to_slice(input, content, &mut out), Ok(len));
    out
}

fn encode(input: &[u8]) -> Vec<u8> {
    encode_as(Content::Text, input)
}

fn decode(text: &[u8]) -> Result<Vec<u8>, QuotedPrintableError> {
    let mut out = vec![0; decoded_len(text)?];
    assert_eq!(decode_to_slice(text, &mut out), Ok(out.len()));
    Ok(out)
}

#[test]
fn printable_text_passes_unchanged() {
    assert_eq!(encode(b"hello world"), b"hello world");
}

#[test]
fn equals_sign_and_high_bytes_are_escaped_with_uppercase_hex() {
    assert_eq!(encode(b"a=b\xff"), b"a=3Db=FF");
}

#[test]
fn space_and_tab_before_a_hard_break_or_at_the_end_are_escaped() {
    assert_eq!(encode(b"a \r\nb\t"), b"a=20\r\nb=09");
}

#[test]
fn hard_break_is_kept_and_a_bare_line_feed_is_escaped() {
    assert_eq!(encode(b"one\r\ntwo\nthree"), b"one\r\ntwo=0Athree");
}

#[test]
fn long_lines_break_softly_within_the_limit() {
    let input = [b'a'; 200];
    let out = encode(&input);
    for line in out.split(|&b| b == b'\n') {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        assert!(line.len() <= MAX_LINE, "line of {} characters", line.len());
    }
    assert_eq!(decode(&out).unwrap(), input);
}

#[test]
fn escapes_are_not_split_across_a_soft_break() {
    // Seventy-four literal characters fill the first line; the escape begins
    // the next one.
    let mut input = vec![b'a'; 74];
    input.push(0xff);
    let out = encode(&input);
    let mut expected = b"a".repeat(74);
    expected.extend_from_slice(b"=\r\n=FF");
    assert_eq!(out, expected);
    assert_eq!(decode(&out).unwrap(), input);
}

#[test]
fn round_trip_covers_every_byte_value() {
    let input: Vec<u8> = (0..=255).collect();
    for content in [Content::Text, Content::Binary] {
        assert_eq!(decode(&encode_as(content, &input)).unwrap(), input);
    }
}

#[test]
fn line_break_in_binary_content_is_escaped() {
    // Rule 4: no hard line break can occur in the encoding of other data.
    let input = b"\x00 \r\n\xff";
    assert_eq!(encode_as(Content::Binary, input), b"=00 =0D=0A=FF");
    assert_eq!(encode_as(Content::Text, input), b"=00=20\r\n=FF");
}

#[test]
fn equals_sign_before_a_lone_line_ending_byte_is_an_invalid_escape() {
    for text in [b"a=\rb", b"a=\nb"] {
        assert_eq!(
            decode(text),
            Err(QuotedPrintableError::InvalidEscape { offset: 1 })
        );
    }
    assert_eq!(
        decode(b"a=\r"),
        Err(QuotedPrintableError::TruncatedEscape { offset: 1 })
    );
}

#[test]
fn soft_break_is_removed_and_transport_padding_before_crlf_is_removed() {
    assert_eq!(decode(b"abc=\r\ndef").unwrap(), b"abcdef");
    assert_eq!(decode(b"abc  \t\r\ndef").unwrap(), b"abc\r\ndef");
}

#[test]
fn transport_padding_is_removed_at_the_end_and_after_a_soft_break_sign() {
    // Rule 3: "any trailing white space on a line must be deleted".
    assert_eq!(decode(b"abc \t").unwrap(), b"abc");
    assert_eq!(decode(b"abc= \t\r\ndef").unwrap(), b"abcdef");
    // Padding does not turn an escape that never ends into a soft break.
    assert_eq!(
        decode(b"abc= "),
        Err(QuotedPrintableError::TruncatedEscape { offset: 3 })
    );
    assert_eq!(
        decode(b"abc= d"),
        Err(QuotedPrintableError::InvalidEscape { offset: 3 })
    );
}

#[test]
fn space_before_a_soft_break_is_content() {
    assert_eq!(decode(b"a =\r\nb").unwrap(), b"a b");
}

#[test]
fn lowercase_hex_is_refused() {
    assert_eq!(
        decode(b"a=3d"),
        Err(QuotedPrintableError::InvalidEscape { offset: 1 })
    );
}

#[test]
fn truncated_escape_is_refused_at_its_equals_sign() {
    assert_eq!(
        decode(b"ab=4"),
        Err(QuotedPrintableError::TruncatedEscape { offset: 2 })
    );
    assert_eq!(
        decode(b"ab="),
        Err(QuotedPrintableError::TruncatedEscape { offset: 2 })
    );
}

#[test]
fn bare_line_feed_and_bare_carriage_return_are_refused() {
    assert_eq!(
        decode(b"a\nb"),
        Err(QuotedPrintableError::InvalidLineEnding { offset: 1 })
    );
    assert_eq!(
        decode(b"a\rb"),
        Err(QuotedPrintableError::InvalidLineEnding { offset: 1 })
    );
}

#[test]
fn non_printable_literal_byte_is_refused_at_its_offset() {
    assert_eq!(
        decode(b"ab\x7f"),
        Err(QuotedPrintableError::InvalidByte {
            offset: 2,
            byte: 0x7f
        })
    );
}

#[test]
fn short_output_reports_the_full_length_and_writes_nothing() {
    let mut out = [b'.'; 7];
    assert_eq!(
        encode_to_slice(b"ab\xff\xff", Content::Text, &mut out),
        Err(QuotedPrintableError::OutputTooShort {
            needed: 8,
            available: 7
        })
    );
    assert_eq!(
        decode_to_slice(b"abcdefgh", &mut out),
        Err(QuotedPrintableError::OutputTooShort {
            needed: 8,
            available: 7
        })
    );
    // A bad text is refused before the size of the output is considered.
    assert_eq!(
        decode_to_slice(b"abc\n", &mut out),
        Err(QuotedPrintableError::InvalidLineEnding { offset: 3 })
    );
    assert_eq!(out, [b'.'; 7]);
}

#[test]
fn empty_input_encodes_and_decodes_to_nothing() {
    assert_eq!(encoded_len(b"", Content::Text), Some(0));
    assert_eq!(decoded_len(b"").unwrap(), 0);
}
