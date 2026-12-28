// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Preserve wire distinctions and bound every type of storage.
#![forbid(unsafe_code)]

use std::borrow::Cow;
use thin_rust_json::{
    Error, Event, Kind, Limits, Options, Reader, first_difference, format, format_into,
};

#[test]
fn preserve_spelling_and_duplicate_members() -> Result<(), Error> {
    let encoded = " \r\n {\"x\" : -0,\"\\u0078\": 1.000E-3000, \"arr\": []} ";
    assert_eq!(format(encoded, Options::exact())?, encoded);
    assert_eq!(
        format(encoded, Options::default())?,
        "{\n  \"x\": -0,\n  \"x\": 1.000E-3000,\n  \"arr\": []\n}"
    );
    assert_eq!(
        format(encoded, Options::sorted()).err().map(|e| e.kind),
        Some(Kind::Duplicate)
    );
    Ok(())
}

#[test]
fn sort_recursively_and_hide_only_requested_values() -> Result<(), Error> {
    let input = r#"{"z":{"x":true,"a":[2,1]},"a":[{"\u0078":[1,{"x":5}],"c":0},false],"b":null}"#;
    let options = Options {
        redact: &["x"],
        ..Options::sorted()
    };
    let expected = r#"{
  "a": [
    {
      "c": 0,
      "x": "[redacted]"
    },
    false
  ],
  "b": null,
  "z": {
    "a": [
      2,
      1
    ],
    "x": "[redacted]"
  }
}"#;
    let mut out = String::from("prefix");
    format_into(input, options, &mut out)?;
    assert_eq!(out, format!("prefix{expected}"));
    assert_eq!(
        format(r#"{"x":{"k":1,"k":0}}"#, options)
            .err()
            .map(|e| e.kind),
        Some(Kind::Duplicate)
    );
    assert!(format(r#"{"x":[0,]}"#, options).is_err());
    assert!(
        format(
            input,
            Options {
                redact: &["x"],
                ..Options::exact()
            }
        )
        .is_err()
    );
    Ok(())
}

#[test]
fn string_forms_are_canonical_and_can_be_borrowed() -> Result<(), Error> {
    let mut reader = Reader::new(br#"["plain","\/\b\f\r\t\n\"\\\u000B"]"#, Limits::default())?;
    assert_eq!(reader.next_event()?, Some(Event::BeginArray));
    assert!(matches!(
        reader.next_event()?,
        Some(Event::String(Cow::Borrowed("plain")))
    ));
    let value = reader.next_event()?;
    assert_eq!(
        format(value.as_slice(), Options::default())?,
        r#""/\b\f\r\t\n\"\\\u000b""#
    );
    Ok(())
}

#[test]
fn refuse_invalid_input_and_restore_the_destination() {
    for invalid in [
        "",
        " ",
        "true 0",
        "nul",
        "NaN",
        "01",
        "1.",
        "-.2",
        "-",
        "+1",
        "1e+",
        "[]]",
        "[1,]",
        "[0 1]",
        "{1:2}",
        r#"{"k"}"#,
        r#"{"k":}"#,
        r#"{"k":false,}"#,
        "\"\n\"",
        r#""\x00""#,
        r#""\u123""#,
        r#""\ud800\u0031""#,
        r#""\udfff""#,
    ] {
        let mut out = String::from("kept");
        let error = format_into(invalid, Options::default(), &mut out).err();
        assert_eq!(error.map(|e| e.kind), Some(Kind::Syntax), "{invalid:?}");
        assert_eq!(out, "kept");
    }
    assert_eq!(
        format(b"\"\xff\"", Options::default()),
        Err(Error {
            kind: Kind::Utf8,
            offset: 1
        })
    );
}

#[test]
fn refuse_invalid_event_sequences() {
    for events in [
        &[Event::BeginArray, Event::EndObject][..],
        &[Event::BeginObject, Event::Null, Event::EndObject],
        &[Event::BeginObject, Event::Key("a".into()), Event::EndObject],
        &[Event::Null, Event::Null],
        &[Event::Number("00")],
        &[Event::BeginArray],
        &[],
    ] {
        assert_eq!(
            format(events, Options::default()).err().map(|e| e.kind),
            Some(Kind::Syntax)
        );
    }
}

#[test]
fn limits_are_inclusive() -> Result<(), Error> {
    let limits = Limits {
        input: 10,
        output: 9,
        depth: 1,
        work: 1,
    };
    let encoded = r#"["\u0078"]"#;
    let options = Options {
        limits,
        ..Options::default()
    };
    assert_eq!(format(encoded, options)?, "[\n  \"x\"\n]");
    for (limit, kind) in [
        (Limits { input: 9, ..limits }, Kind::Input),
        (
            Limits {
                output: 8,
                ..limits
            },
            Kind::Output,
        ),
        (Limits { depth: 0, ..limits }, Kind::Depth),
        (Limits { work: 0, ..limits }, Kind::Work),
    ] {
        assert_eq!(
            format(
                encoded,
                Options {
                    limits: limit,
                    ..options
                }
            )
            .err()
            .map(|e| e.kind),
            Some(kind)
        );
    }
    assert_eq!(
        format(
            r#"{"k":1}"#,
            Options {
                limits,
                ..Options::sorted()
            }
        )
        .err()
        .map(|e| e.kind),
        Some(Kind::Work)
    );
    Ok(())
}

#[test]
fn report_the_first_different_value() -> Result<(), Error> {
    for (left, right, expected) in [
        (
            r#"[{},{"a/b":{"~":[1,2]}}]"#,
            r#"[{},{"a/b":{"~":[1]}}]"#,
            Some("/1/a~1b/~0/1"),
        ),
        (r#"{"a":0}"#, r#"{"b":0}"#, Some("/a")),
        ("{}", r#"{"":1}"#, Some("/")),
        ("[0]", "[0.0]", Some("/0")),
        ("null", "true", Some("")),
        ("0", " 0 ", None),
    ] {
        assert_eq!(
            first_difference(left, right, Options::default())?.as_deref(),
            expected
        );
    }
    assert_eq!(
        first_difference("0", " 0 ", Options::exact())?.as_deref(),
        Some("")
    );
    assert_eq!(
        first_difference(r#"{"a":1,"b":2}"#, r#"{"b":2,"a":1}"#, Options::sorted())?,
        None
    );
    Ok(())
}
