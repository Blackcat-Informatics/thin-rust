// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! RFC 8259 events, JSON Lines framing and large-file resource boundaries.
#![forbid(unsafe_code)]

use thin_rust_json::{Error, Event, JsonLines, Kind, Limits, Options, StreamReader, Writer};

// Exercise both raw UTF-8 and surrogate escapes, a repeated name,
// heterogeneous arrays, punctuation inside strings and a large exponent.
const RECORD: &str = r#"{"version":"2.1.0-rc.3+build.7","data":[{"k":1,"\u006b":-0.0100E+3000,"🐈":"\ud83d\udc08\n\"\\"},[{},[],true,false,null]],"note":",:]{"}"#;
const EXPECTED: &str = r#"{"version":"2.1.0-rc.3+build.7","data":[{"k":1,"k":-0.0100E+3000,"🐈":"🐈\n\"\\"},[{},[],true,false,null]],"note":",:]{"}"#;

fn render(input: &[u8], width: usize, max: usize) -> Result<String, Error> {
    let options = Options::default();
    let mut reader = StreamReader::new(options.limits, max);
    let mut output = String::new();
    let mut buffer = String::from("prefix");
    let mut writer = Writer::compact(&mut buffer, options);
    for mut chunk in input.chunks(width) {
        while let Some(event) = reader.next_event(&mut chunk)? {
            writer.event(&event)?;
            writer.drain(|text| {
                output.push_str(text);
                Ok(())
            })?;
        }
    }
    if let Some(event) = reader.finish()? {
        writer.event(&event)?;
    }
    writer.drain(|text| {
        output.push_str(text);
        Ok(())
    })?;
    assert_eq!(writer.written(), output.len());
    writer.finish()?;
    assert_eq!(buffer, "prefix");
    Ok(output)
}

#[test]
fn split_tokens_and_separators_preserve_events() -> Result<(), Error> {
    for width in 1..=RECORD.len() {
        assert_eq!(render(RECORD.as_bytes(), width, 64)?, EXPECTED);
    }
    let mut input = StreamReader::new(
        Limits {
            input: 1,
            ..Limits::default()
        },
        1,
    );
    assert!(input.next_event(&mut b"1".as_slice())?.is_none());
    assert_eq!(
        input.next_event(&mut b" ".as_slice()),
        Err(Error {
            kind: Kind::Input,
            offset: 1
        })
    );
    assert_eq!(render(b" -4e-10", 1, 6)?, "-4e-10");
    for width in [1, 3, 64] {
        for bad in [
            "",
            "[",
            "[1,]",
            "[1 2]",
            "1e+",
            "01",
            "nul",
            "é",
            "[🐈]",
            "trué",
            "\u{feff}null",
            "false true",
            r#"{"x":1,}"#,
            r#"{"a" 1}"#,
            r#"{"a":}"#,
            r#""\uD800""#,
            r#""\""#,
        ] {
            assert_eq!(
                render(bad.as_bytes(), width, 64).err().map(|e| e.kind),
                Some(Kind::Syntax),
                "{bad:?}"
            );
        }
        assert_eq!(
            render(b"[\"\xff\"]", width, 16),
            Err(Error {
                kind: Kind::Utf8,
                offset: 2
            })
        );
        assert_eq!(render(b"[\"ab\"]", width, 4)?, r#"["ab"]"#);
        assert_eq!(
            render(b"[\"ab\"]", width, 3),
            Err(Error {
                kind: Kind::Token,
                offset: 4
            })
        );
    }
    Ok(())
}

#[test]
fn lines_handle_crlf_blank_records_and_final_input() -> Result<(), Error> {
    let mut formatter = thin_rust_json::Formatter::default();
    let mut out = String::new();
    let mut options = Options::default();
    formatter.format_line(RECORD, options, &mut out)?;
    options.limits.output = 1;
    assert_eq!(
        formatter.format_line("0", options, &mut out),
        Err(Error {
            kind: Kind::Output,
            offset: 1
        })
    );
    assert_eq!(out, format!("{EXPECTED}\n"));
    let wire = format!("{RECORD}\r\n0\n{RECORD}");
    let limits = Limits {
        input: RECORD.len() + 1,
        ..Limits::default()
    };
    for width in 1..=wire.len() {
        let mut lines = JsonLines::new(limits);
        let mut count = 0;
        for mut chunk in wire.as_bytes().chunks(width) {
            while let Some(mut record) = lines.next_record(&mut chunk)? {
                assert_eq!(record.skip_value()?, if count == 0 { RECORD } else { "0" });
                record.finish()?;
                count += 1;
            }
        }
        assert_eq!(count, 2);
        let mut last = lines.finish()?.ok_or(Error {
            kind: Kind::Syntax,
            offset: 0,
        })?;
        assert_eq!(last.skip_value()?, RECORD);
        last.finish()?;
        assert_eq!(lines.line(), 3);
    }
    let mut lines = JsonLines::new(Limits { input: 2, ..limits });
    let mut chunk = b"12\n\n".as_slice();
    assert_eq!(
        lines
            .next_record(&mut chunk)?
            .map(thin_rust_json::Reader::finish),
        Some(Ok(()))
    );
    assert_eq!(lines.retained_bytes(), 0);
    assert_eq!(
        lines
            .next_record(&mut chunk)?
            .map(thin_rust_json::Reader::finish),
        Some(Err(Error {
            kind: Kind::Syntax,
            offset: 0
        }))
    );
    assert!(lines.finish()?.is_none());
    assert!(lines.next_record(&mut b"12".as_slice())?.is_none());
    assert_eq!(
        lines.next_record(&mut b"3\n".as_slice()).err(),
        Some(Error {
            kind: Kind::Input,
            offset: 2
        })
    );
    Ok(())
}

#[test]
fn draining_respects_sorting_sink_errors_and_total_budget() -> Result<(), Error> {
    let mut options = Options::sorted();
    options.limits.output = 13;
    let mut buf = String::new();
    let mut out = Writer::compact(&mut buf, options);
    out.event(&Event::BeginObject)?;
    out.key("b")?;
    out.number("0")?;
    assert_eq!(out.drain(|_| Err(())), Ok(()));
    out.key("a")?;
    out.number("1")?;
    out.event(&Event::EndObject)?;
    assert_eq!(out.drain(|_| Err(())), Err(()));
    out.drain(|s| {
        assert_eq!(s, r#"{"a":1,"b":0}"#);
        Ok(())
    })?;
    out.finish()?;
    options.limits.output = 2;
    let mut out = Writer::compact(&mut buf, options);
    out.event(&Event::BeginArray)?;
    out.drain(|_| Ok(()))?;
    out.number("0")?;
    assert_eq!(
        out.event(&Event::EndArray),
        Err(Error {
            kind: Kind::Output,
            offset: 2
        })
    );
    Ok(())
}
