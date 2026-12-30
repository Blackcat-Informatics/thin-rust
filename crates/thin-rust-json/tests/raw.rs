// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Raw string tokens: the reader checks each escape's spelling and keeps the
//! body as written, and a caller decodes it once through its own account.

#![forbid(unsafe_code)]

use std::borrow::Cow;

use thin_rust_allocation::{Ceiling, Memory, StorageError};
use thin_rust_json::{AccountedError, Error, Kind, Limits, RawEvent, RawLocated, Reader};

/// Every raw event of `source`, read to the end.
fn raw_events(source: &str) -> Result<Vec<RawLocated<'_>>, Error> {
    let mut reader = Reader::text(source, Limits::default())?;
    let mut events = Vec::new();
    while let Some(event) = reader.next_raw_located()? {
        events.push(event);
    }
    Ok(events)
}

/// The first string value of `source`, which is not a member name.
fn first_body(source: &str) -> Option<thin_rust_json::RawText<'_>> {
    raw_events(source)
        .ok()?
        .into_iter()
        .find_map(|event| match event.event {
            RawEvent::String(text) => Some(text),
            _ => None,
        })
}

#[test]
fn a_lone_surrogate_value_is_kept_as_written_and_refused_when_decoded() {
    let source = r#"{"a":"\ud800"}"#;
    let value = raw_events(source)
        .expect("the reader accepts a lone surrogate value")
        .into_iter()
        .find_map(|event| match event.event {
            RawEvent::String(text) => Some(text),
            _ => None,
        })
        .expect("a string value");
    assert_eq!(value.as_written(), r"\ud800");
    assert_eq!(
        value.start(),
        6,
        "the body follows the opening quotation mark"
    );
    assert!(
        value.plain().is_none(),
        "an escaped body is not verified text"
    );

    let mut account = Ceiling(4096);
    let mut memory = Memory::new(&mut account);
    let refusal = value
        .decode_with_memory(&mut memory)
        .expect_err("an unpaired surrogate is refused by the decoder");
    assert_eq!(
        refusal,
        AccountedError::Json(Error {
            kind: Kind::Syntax,
            offset: 12,
        }),
        "the offset is the source offset of the byte that ends the body"
    );
}

#[test]
fn a_lone_surrogate_member_name_is_refused_at_its_escape_when_decoded() {
    let source = r#"{"\ud800":1}"#;
    let key = raw_events(source)
        .expect("the reader accepts a lone surrogate name")
        .into_iter()
        .find_map(|event| match event.event {
            RawEvent::Key(text) => Some(text),
            _ => None,
        })
        .expect("a key");
    assert_eq!(key.as_written(), r"\ud800");
    let mut account = Ceiling(4096);
    let mut memory = Memory::new(&mut account);
    assert_eq!(
        key.decode_with_memory(&mut memory),
        Err(AccountedError::Json(Error {
            kind: Kind::Syntax,
            offset: 8,
        }))
    );
}

#[test]
fn a_surrogate_pair_is_kept_as_written_and_decodes_to_one_character() {
    let text = first_body(r#"{"k":"\ud83d\ude00"}"#).expect("a string value");
    assert_eq!(text.as_written(), r"\ud83d\ude00");
    let mut account = Ceiling(4096);
    let mut memory = Memory::new(&mut account);
    assert_eq!(
        text.decode_with_memory(&mut memory).expect("paired"),
        "\u{1f600}"
    );
}

#[test]
fn a_plain_body_is_verified_text_borrowed_from_the_source() {
    let text = first_body(r#"{"k":"v"}"#).expect("a string value");
    assert_eq!(text.plain(), Some("v"));
    assert_eq!(text.start(), 6);
    let mut account = Ceiling(0);
    let mut memory = Memory::new(&mut account);
    let decoded = text
        .decode_with_memory(&mut memory)
        .expect("a plain body admits nothing");
    assert!(matches!(decoded, Cow::Borrowed("v")));
}

#[test]
fn a_refused_storage_reports_the_source_offset_of_the_refused_piece() {
    let source = format!(r#"{{"k":"\t{}"}}"#, "x".repeat(40));
    let text = first_body(&source).expect("a string value");
    let mut account = Ceiling(16);
    let mut memory = Memory::new(&mut account);
    let refusal = text
        .decode_with_memory(&mut memory)
        .expect_err("the account refuses the growth");
    assert!(matches!(
        refusal,
        AccountedError::Storage {
            error: StorageError::AdmissionFailed,
            offset: 8,
        }
    ));
}

#[test]
fn grammar_refusals_match_the_decoder_for_every_escape_letter_and_cut_escape() {
    let mut inputs: Vec<String> = (0..=0x7f_u8)
        .map(|byte| format!("{{\"a\":\"\\{}\"}}", char::from(byte)))
        .collect();
    inputs.extend(
        [
            r#"{"a":"\uZZZZ"}"#,
            r#"{"a":"\u12"}"#,
            r#"{"\q":1}"#,
            r#"{"a":"x\"#,
            r#"{"a":"x"#,
            "{\"a\":\"x\u{1}\"}",
        ]
        .map(String::from),
    );
    for source in &inputs {
        assert_eq!(drain_raw(source), drain_decoded(source), "{source:?}");
    }
    assert_eq!(
        drain_raw(r#"["\ud800\q"]"#),
        Err(Error {
            kind: Kind::Syntax,
            offset: 9,
        }),
        "a bad escape after an unpaired surrogate is still refused"
    );
}

#[test]
fn the_input_and_depth_limits_apply_and_the_work_limit_is_unused() {
    let source = r#"["\nabcdef"]"#;
    let read = |limits| -> Result<(), Error> {
        let mut reader = Reader::text(source, limits)?;
        while reader.next_raw_located()?.is_some() {}
        Ok(())
    };
    let limits = Limits {
        work: 0,
        ..Limits::default()
    };
    assert_eq!(read(limits), Ok(()));
    let shallow = Limits { depth: 0, ..limits };
    assert_eq!(read(shallow).map_err(|error| error.kind), Err(Kind::Depth));
    let short = Limits {
        input: source.len() - 1,
        ..limits
    };
    assert_eq!(read(short).map_err(|error| error.kind), Err(Kind::Input));
}

fn drain_raw(source: &str) -> Result<(), Error> {
    let mut reader = Reader::text(source, Limits::default())?;
    while reader.next_raw_located()?.is_some() {}
    Ok(())
}

fn drain_decoded(source: &str) -> Result<(), Error> {
    let mut reader = Reader::text(source, Limits::default())?;
    while reader.next_located()?.is_some() {}
    Ok(())
}
