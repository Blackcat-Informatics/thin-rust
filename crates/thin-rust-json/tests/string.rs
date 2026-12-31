// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The body of a JSON string, decoded and encoded without a document.

#![forbid(unsafe_code)]

use std::borrow::Cow;

use thin_rust_allocation::{Ceiling, Memory, StorageError};
use thin_rust_json::{
    AccountedError, Error, Kind, Options, Writer, escape_controls_into, escape_controls_pieces,
    escape_into, escape_pieces, unescape_into, unescape_into_with_memory, unescape_with_memory,
};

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

#[test]
fn accounted_decoding_gives_the_plain_text_for_every_escape_form() {
    let body = r#"\"\\\/\b\f\n\r\t\u0041\u00e9\ud83d\ude08 tail"#;
    let mut account = Ceiling(4096);
    let mut memory = Memory::new(&mut account);
    let mut out = String::new();
    unescape_into_with_memory(body, &mut out, &mut memory).expect("admitted");
    assert_eq!(out, decode(body).expect("plain"));
}

#[test]
fn a_body_without_an_escape_is_borrowed_and_admits_nothing() {
    let mut account = Ceiling(0);
    let mut memory = Memory::new(&mut account);
    let body = "plain é 🐈";
    let text = unescape_with_memory(body, &mut memory).expect("borrowed");
    assert!(matches!(text, Cow::Borrowed(found) if found == body));
}

#[test]
fn a_body_with_an_escape_is_decoded_into_an_admitted_string() {
    let mut account = Ceiling(4096);
    let mut memory = Memory::new(&mut account);
    let text = unescape_with_memory(r"a\tb", &mut memory).expect("decoded");
    assert_eq!(text, "a\tb");
    assert!(matches!(text, Cow::Owned(_)));
}

#[test]
fn a_refused_admission_reports_the_offset_and_keeps_the_destination() {
    let mut account = Ceiling(16);
    let mut memory = Memory::new(&mut account);
    let mut out = String::new();
    memory.push_str(&mut out, "keep").expect("admitted");
    let body = format!(r"ab\t{}", "x".repeat(40));
    let refusal = unescape_into_with_memory(&body, &mut out, &mut memory)
        .expect_err("the account refuses the growth");
    assert!(matches!(
        refusal,
        AccountedError::Storage {
            error: StorageError::AdmissionFailed,
            offset: 4
        }
    ));
    assert_eq!(out, "keep");
}

#[test]
fn a_malformed_body_is_refused_with_the_plain_offset() {
    let mut account = Ceiling(64);
    let mut memory = Memory::new(&mut account);
    let mut out = String::new();
    let refusal =
        unescape_into_with_memory(r"a\x", &mut out, &mut memory).expect_err("an unknown escape");
    assert_eq!(
        refusal,
        AccountedError::Json(Error {
            kind: Kind::Syntax,
            offset: 2
        })
    );
    assert_eq!(out, "");
}

#[test]
fn the_pieces_of_the_writer_concatenate_to_the_buffer_form() {
    let text = "tab\tquote\"back\\ctl\u{1}ü🐈end";
    let mut joined = String::new();
    escape_pieces(text, |piece| {
        joined.push_str(piece);
        Ok::<(), core::convert::Infallible>(())
    })
    .expect("infallible sink");
    let mut out = String::new();
    escape_into(text, &mut out).expect("encodes");
    assert_eq!(joined, out);
}

#[test]
fn the_first_refusal_of_a_sink_stops_the_writer_and_is_returned_unchanged() {
    #[derive(Debug, PartialEq, Eq)]
    struct Full {
        after: usize,
    }
    let mut pieces = Vec::new();
    let result = escape_pieces("a\"b\nc", |piece| {
        pieces.push(piece.to_owned());
        if pieces.len() == 3 {
            Err(Full {
                after: pieces.len(),
            })
        } else {
            Ok(())
        }
    });
    assert_eq!(result, Err(Full { after: 3 }));
    assert_eq!(pieces, ["a", "\\\"", "b"]);
}

#[test]
fn the_accounted_and_plain_decoders_agree_on_text_and_on_the_first_failing_offset() {
    for body in [
        r"a\tb",
        r"\ud83d\ude08",
        r"a\u12",
        r"\ud83dx",
        r"a\x",
        "a\"b",
        "a\u{1f}b",
    ] {
        let mut account = Ceiling(4096);
        let mut memory = Memory::new(&mut account);
        let mut accounted = String::new();
        let accounted =
            unescape_into_with_memory(body, &mut accounted, &mut memory).map(|()| accounted);
        let plain = decode(body);
        match (accounted, plain) {
            (Ok(text), Ok(expected)) => assert_eq!(text, expected, "{body:?}"),
            (Err(AccountedError::Json(error)), Err(expected)) => {
                assert_eq!(error, expected, "{body:?}");
            }
            other => panic!("decoders disagree on {body:?}: {other:?}"),
        }
    }
}

#[test]
fn a_refused_decode_releases_what_it_admitted() {
    let mut account = Ceiling(64);
    let mut memory = Memory::new(&mut account);
    unescape_with_memory(r"aaaaaaaaaaaaaaaa\x", &mut memory).expect_err("an unknown escape");
    assert_eq!(memory.admitted_bytes(), 0);
    let long = format!(r"a\t{}", "x".repeat(100));
    unescape_with_memory(&long, &mut memory).expect_err("the account refuses the growth");
    assert_eq!(memory.admitted_bytes(), 0);
}

/// INVARIANT: the control spelling writes the short forms `\"`, `\\`, `\n`, `\r` and `\t`,
/// writes every other control scalar as `\u00xx`, and writes every other scalar as itself.
#[test]
fn the_control_spelling_escapes_every_control_scalar_and_keeps_the_rest() {
    let mut out = String::new();
    escape_controls_into(
        "\"\\\n\r\t\u{8}\u{c}\u{1}\u{7f}\u{85}\u{9f}\u{a0}/\u{2028}",
        &mut out,
    )
    .expect("encodes");
    assert_eq!(
        out,
        "\\\"\\\\\\n\\r\\t\\u0008\\u000c\\u0001\\u007f\\u0085\\u009f\u{a0}/\u{2028}"
    );

    let mut out = String::new();
    escape_controls_into("\u{1f600}\u{10ffff}", &mut out).expect("encodes");
    assert_eq!(out, "\u{1f600}\u{10ffff}");
}

/// INVARIANT: the donor's rustdoc example of the control spelling is pinned.
#[test]
fn the_control_spelling_matches_the_documented_example() {
    let mut out = String::new();
    escape_controls_into("tab\there\u{85}", &mut out).expect("encodes");
    assert_eq!(out, "tab\\there\\u0085");
}

/// INVARIANT: every C0 and C1 control scalar, other than the short forms, has the escape
/// `\u00xx` with lowercase digits, and the output carries no raw control scalar.
#[test]
fn every_control_scalar_is_escaped_and_the_output_has_no_raw_control() {
    let controls = (0_u32..0x20)
        .filter(|code| !matches!(code, 0x09 | 0x0a | 0x0d))
        .chain(0x7f..=0x9f);
    for code in controls {
        let ch = char::from_u32(code).expect("a scalar");
        let mut out = String::new();
        escape_controls_into(&ch.to_string(), &mut out).expect("encodes");
        assert_eq!(out, format!("\\u00{code:02x}"), "U+{code:04X}");
        assert!(!out.chars().any(char::is_control));
    }
}

/// INVARIANT: each escape of the control spelling is passed to the sink as one piece, so
/// a sink that refuses partway never holds half an escape.
#[test]
fn each_control_escape_is_one_piece() {
    let mut pieces = Vec::new();
    escape_controls_pieces("a\u{1}\u{7f}b", |piece| {
        pieces.push(piece.to_owned());
        Ok::<(), core::convert::Infallible>(())
    })
    .expect("encodes");
    assert_eq!(pieces, ["a", "\\u0001", "\\u007f", "b"]);
}

/// INVARIANT: the control spelling decodes to the text it encodes, for every control
/// scalar and for the quotation mark and backslash.
#[test]
fn the_control_spelling_round_trips_through_the_reader() {
    let text: String = (0_u32..=0x9f)
        .filter_map(char::from_u32)
        .chain(['"', '\\'])
        .collect();
    let mut body = String::new();
    escape_controls_into(&text, &mut body).expect("encodes");
    assert_eq!(decode(&body).expect("decodes"), text);
}
