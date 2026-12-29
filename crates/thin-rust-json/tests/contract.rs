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

#[test]
fn borrowed_events_and_skips_keep_wire_ranges_and_check_the_suffix() -> Result<(), Error> {
    // RFC 8259 sections 4 and 7. The source includes an escaped supplementary scalar.
    let wire = r#" {"a\u002fb" : [1.0e+2, "\uD83D\uDC08"] , "x":true}  "#;
    let limits = Limits::default();
    let mut reader = Reader::text(wire, limits)?;
    let mut scratch = String::from("old");
    assert_eq!(reader.next_event()?, Some(Event::BeginObject));
    assert_eq!(
        reader.next_event_into(&mut scratch)?,
        Some(Event::Key(Cow::Borrowed("a/b")))
    );
    assert_eq!(wire.get(reader.span()), Some(r#""a\u002fb""#));
    let raw = reader.skip_value()?;
    assert_eq!(raw, r#"[1.0e+2, "\uD83D\uDC08"]"#);
    assert_eq!(wire.get(reader.span()), Some(raw));
    reader.finish()?;
    for end in 0..wire.trim_end().len() {
        assert!(thin_rust_json::validate(&wire.as_bytes()[..end], limits).is_err());
    }
    let mut trailing = Reader::text("[1] trailing", limits)?;
    assert_eq!(trailing.skip_value()?, "[1]");
    assert_eq!(
        trailing.finish(),
        Err(Error {
            kind: Kind::Syntax,
            offset: 4
        })
    );
    let strict = Limits { work: 3, ..limits };
    let mut reader = Reader::text(raw, strict)?;
    let failure = reader.skip_value().err();
    assert_eq!(failure, thin_rust_json::validate_str(raw, strict).err());
    assert_eq!(
        failure,
        Some(Error {
            kind: Kind::Work,
            offset: 22
        })
    );
    Ok(())
}

#[test]
fn compact_sorting_and_duplicate_checks_recover_after_refusal() -> Result<(), Error> {
    use thin_rust_json::Formatter;
    let mut out = String::from("prefix");
    let mut writer = Formatter::default().compact().unique_keys();
    let options = Options::default();
    let bad = r#"{"z":{"x":1,"\u0078":2}}"#;
    assert_eq!(
        writer
            .format_into(bad, options, &mut out)
            .err()
            .map(|e| e.kind),
        Some(Kind::Duplicate)
    );
    assert_eq!(out, "prefix");
    let input = r#"{"z":{"🌐":1,"a":-0.0},"b":"\u0022\n\\"}"#;
    writer.format_into(input, options, &mut out)?;
    assert_eq!(out, r#"prefix{"z":{"🌐":1,"a":-0.0},"b":"\"\n\\"}"#);
    out.clear();
    writer.format_into(input, Options::sorted(), &mut out)?;
    assert_eq!(out, r#"{"b":"\"\n\\","z":{"a":-0.0,"🌐":1}}"#);
    writer.release();
    out.clear();
    writer.write_with(options, &mut out, |sink| {
        sink.event(&Event::BeginObject)?;
        sink.key("a\"")?;
        sink.string("b\n")?;
        sink.event(&Event::EndObject)
    })?;
    assert_eq!(out, r#"{"a\"":"b\n"}"#);
    assert_eq!(
        writer
            .format_into("0", Options::exact(), &mut out)
            .err()
            .map(|e| e.kind),
        Some(Kind::Exact)
    );
    assert_eq!(
        first_difference(bad, bad, Options::sorted())
            .err()
            .map(|e| e.kind),
        Some(Kind::Duplicate)
    );
    Ok(())
}

#[test]
fn long_strings_check_controls_before_delimiters_and_deep_values_stay_iterative()
-> Result<(), Error> {
    let wire = format!("\"{}\u{1f}\\n\"", "🌐".repeat(18));
    assert_eq!(
        thin_rust_json::validate_str(&wire, Limits::default()),
        Err(Error {
            kind: Kind::Syntax,
            offset: 73
        })
    );
    let controls = format!("{}{}", "a".repeat(519), "abcdefgh\n".repeat(64));
    let events = [Event::String(Cow::Borrowed(&controls))];
    assert_eq!(
        format(events.as_slice(), Options::default())?,
        format!("\"{}\"", controls.replace('\n', "\\n"))
    );
    let input = format!("{}null{}", "[".repeat(2048), "]".repeat(2048));
    let mut options = Options::default();
    options.limits.depth = 2048;
    let mut out = String::new();
    let mut workspace = thin_rust_json::Formatter::default().compact();
    workspace.format_into(&input, options, &mut out)?;
    assert_eq!(out, input);
    options.limits.depth -= 1;
    assert_eq!(
        workspace.format_into(&input, options, &mut out),
        Err(Error {
            kind: Kind::Depth,
            offset: 2047
        })
    );
    assert_eq!(out, input);
    Ok(())
}

#[test]
fn batches_keep_decoded_text_and_check_the_suffix() -> Result<(), Error> {
    let mut reader = Reader::text(r#"["a\n","raw","\t",0,""]"#, Limits::default())?;
    let mut slots = [Event::Null, Event::Null];
    assert_eq!(reader.read_batch(&mut slots)?, 2);
    assert_eq!(
        slots,
        [Event::BeginArray, Event::String(Cow::Owned("a\n".into()))]
    );
    assert_eq!(reader.read_batch(&mut slots)?, 2);
    assert!(matches!(slots[0], Event::String(Cow::Borrowed("raw"))));
    assert!(matches!(&slots[1], Event::String(Cow::Owned(s)) if s == "\t"));
    assert_eq!(reader.read_batch(&mut slots)?, 2);
    assert_eq!(slots, [Event::Number("0"), Event::String("".into())]);
    assert_eq!(reader.read_batch(&mut slots)?, 1);
    assert_eq!(slots[0], Event::EndArray);
    assert_eq!(reader.read_batch(&mut slots)?, 0);
    let mut reader = Reader::text("[0,]", Limits::default())?;
    assert_eq!(reader.read_batch(&mut slots)?, 2);
    assert_eq!(
        reader.read_batch(&mut slots),
        Err(Error {
            kind: Kind::Syntax,
            offset: 3
        })
    );
    Ok(())
}

#[test]
fn selection_borrows_first_matches_and_checks_skipped_content() -> Result<(), Error> {
    let mut fields = [("x", None), ("absent", Some("stale")), ("k", None)];
    let mut scratch = String::new();
    let mut reader = Reader::text(
        r#"[{"\u0078": -0.1E+2, "x":3,"k": [1, "\n"] },0]"#,
        Limits::default(),
    )?;
    assert_eq!(reader.next_event()?, Some(Event::BeginArray));
    reader.select_fields(&mut fields, &mut scratch)?;
    assert_eq!(
        fields,
        [
            ("x", Some("-0.1E+2")),
            ("absent", None),
            ("k", Some(r#"[1, "\n"]"#))
        ]
    );
    assert_eq!(reader.next_event()?, Some(Event::Number("0")));
    reader.finish()?;
    for (input, kind) in [
        (r#"{"x":1,"unused":[0,]}"#, Kind::Syntax),
        (r#"{"x":1,"unused":"\n"}"#, Kind::Work),
        ("[]", Kind::Syntax),
    ] {
        let mut reader = Reader::text(
            input,
            Limits {
                work: 0,
                ..Limits::default()
            },
        )?;
        assert_eq!(
            reader
                .select_fields(&mut fields[..1], &mut scratch)
                .err()
                .map(|e| e.kind),
            Some(kind)
        );
    }
    Ok(())
}
