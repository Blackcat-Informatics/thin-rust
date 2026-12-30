// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The body of a JSON string, decoded and encoded without a document.

#![forbid(unsafe_code)]

use thin_rust_json::{Error, Kind, Options, Writer, escape_into, unescape_into};

fn decode(body: &str) -> Result<String, Error> {
    let mut out = String::new();
    unescape_into(body, &mut out).map(|()| out)
}

fn refused(body: &str, offset: usize) {
    assert_eq!(
        decode(body),
        Err(Error {
            kind: Kind::Syntax,
            offset
        }),
        "{body:?}"
    );
}

#[test]
fn every_escape_form_of_rfc_8259_decodes() {
    assert_eq!(
        decode(r#"\"\\\/\b\f\n\r\t\u0041\u00e9\ud83d\ude08"#).expect("escapes"),
        "\"\\/\u{8}\u{c}\n\r\tA\u{e9}\u{1f608}"
    );
    assert_eq!(decode("").expect("empty"), "");
    assert_eq!(decode("plain é 🐈").expect("text"), "plain é 🐈");
    assert_eq!(decode(r"\u0000").expect("nul"), "\0");
}

#[test]
fn an_escape_that_stops_short_is_refused_at_the_end_of_the_body() {
    refused(r"\", 1);
    refused(r"a\u12", 5);
    refused(r"\ud83d\u", 8);
    refused(r"\ud83d\udc", 10);
}

#[test]
fn a_lone_surrogate_is_refused_at_the_byte_that_breaks_it() {
    refused(r"\ud83dx", 6);
    refused(r"\ude08", 6);
    refused(r"\ud83d\u0041", 12);
}

#[test]
fn an_unknown_escape_and_a_bad_digit_are_refused_at_their_byte() {
    refused(r"a\x", 2);
    refused(r"\u00g0", 4);
}

#[test]
fn a_raw_quotation_mark_or_control_character_is_refused() {
    refused("a\"b", 1);
    refused("a\nb", 1);
    refused("\u{1f}", 0);
}

#[test]
fn a_refusal_leaves_the_output_as_it_was() {
    let mut out = String::from("keep");
    let refusal = unescape_into(r"ok\u0041\ud800", &mut out).expect_err("a lone surrogate");
    assert_eq!(refusal.offset, 14);
    assert_eq!(out, "keep");
}

#[test]
fn every_short_escape_and_control_encodes_as_the_writer_does() {
    let text = "\"\\\n\r\t\u{8}\u{c}\u{1}\u{1f}é🐈 \u{7f}";
    let mut out = String::new();
    escape_into(text, &mut out).expect("encodes");
    assert_eq!(out, "\\\"\\\\\\n\\r\\t\\b\\f\\u0001\\u001fé🐈 \u{7f}");
}

#[test]
fn encoding_matches_the_writer_for_every_character_of_the_ascii_range() {
    for code in 0..=0x7f_u8 {
        let text = char::from(code).to_string();
        let mut quoted = String::new();
        let mut writer = Writer::new(&mut quoted, Options::default());
        writer.string(&text).expect("writes");
        writer.finish().expect("finishes");
        let body = quoted
            .strip_prefix('"')
            .and_then(|rest| rest.strip_suffix('"'))
            .expect("quoted");
        let mut out = String::new();
        escape_into(&text, &mut out).expect("encodes");
        assert_eq!(out, body, "character {code:#04x}");
    }
}

#[test]
fn encoding_then_decoding_gives_the_text_back() {
    let text: String = (0..=0x7f_u8)
        .map(char::from)
        .chain(['é', '\u{fffd}', '🐈', '\u{10ffff}'])
        .collect();
    let mut body = String::new();
    escape_into(&text, &mut body).expect("encodes");
    assert_eq!(decode(&body).expect("decodes"), text);
}
