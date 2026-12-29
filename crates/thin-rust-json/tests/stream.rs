// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! RFC 8259 events, JSON Lines framing and large-file resource boundaries.
#![forbid(unsafe_code)]

use std::num::NonZeroUsize;
use thin_rust_json::{
    Error, Event, Fragment, FragmentReader, JsonLines, Kind, Limits, Options, StreamReader, Writer,
};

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

#[test]
fn token_limit_precedes_decoding_at_every_split() {
    for (bytes, max) in [(b"01".as_slice(), 1), (b"1-2", 1), (b"\"\xff\"", 2)] {
        for width in 1..=bytes.len() {
            let mut reader = StreamReader::new(Limits::default(), max);
            let result = bytes.chunks(width).try_for_each(|chunk| {
                reader.visit_chunk(chunk, |_| {
                    Err(Error {
                        kind: Kind::Output,
                        offset: 0,
                    })
                })
            });
            assert_eq!(
                result,
                Err(Error {
                    kind: Kind::Token,
                    offset: max
                })
            );
        }
    }
}

#[test]
fn chunk_visit_propagates_cancellation_and_final_number() -> Result<(), Error> {
    let mut reader = StreamReader::new(Limits::default(), 8);
    let stop = Error {
        kind: Kind::Output,
        offset: 123,
    };
    reader.visit_chunk(b"-1e", |_| Err(stop))?;
    reader.visit_chunk(b"2", |_| Err(stop))?;
    assert_eq!(reader.finish()?, Some(Event::Number("-1e2")));
    let mut reader = StreamReader::new(Limits::default(), 8);
    assert_eq!(
        reader.visit_chunk(b"[true,false]", |event| {
            if event == Event::Bool(true) {
                Err(stop)
            } else {
                Ok(())
            }
        }),
        Err(stop)
    );
    assert_eq!(reader.position(), 5);
    Ok(())
}

fn fragments(input: &[u8], width: usize, max: usize) -> Result<String, Error> {
    let mut reader = FragmentReader::new(
        Limits {
            work: 0,
            ..Limits::default()
        },
        32,
        max,
    );
    let mut output = String::new();
    let mut buffer = String::new();
    let mut writer = Writer::compact(&mut buffer, Options::default());
    for mut chunk in input.chunks(width) {
        while let Some(part) = reader.next_fragment(&mut chunk)? {
            writer.fragment(&part)?;
            writer.drain(|s| {
                output.push_str(s);
                Ok(())
            })?;
        }
        assert_eq!(chunk, []);
    }
    if let Some(part) = reader.finish()? {
        writer.fragment(&part)?;
    }
    writer.finish()?;
    output.push_str(&buffer);
    Ok(output)
}

#[test]
fn fragments_decode_split_scalars_and_enforce_encoded_limits() -> Result<(), Error> {
    for width in 1..=RECORD.len() {
        assert_eq!(fragments(RECORD.as_bytes(), width, 64)?, EXPECTED);
    }
    for width in [1, 2, 7, 32] {
        assert_eq!(fragments(br#"{"":""}"#, width, 2)?, r#"{"":""}"#);
        assert_eq!(fragments(br#""\u0000""#, width, 8)?, r#""\u0000""#);
        assert_eq!(
            fragments(br#""\u0000""#, width, 7),
            Err(Error {
                kind: Kind::Token,
                offset: 7
            })
        );
        for (bad, kind, offset) in [
            (b"\"x\xed\xa0\x80\"".as_slice(), Kind::Utf8, 2),
            (b"\"x\xf0\x9f", Kind::Utf8, 2),
            (b"\"x\n\"", Kind::Syntax, 2),
            (br#""\ud800\u0061""#, Kind::Syntax, 13),
            (br#""\udc00""#, Kind::Syntax, 7),
            (br#""\u1"#, Kind::Syntax, 4),
            (br#""\uAfG1""#, Kind::Syntax, 5),
        ] {
            assert_eq!(fragments(bad, width, 32), Err(Error { kind, offset }));
        }
    }
    Ok(())
}

#[test]
fn long_string_needs_no_heap_or_decode_buffer() -> Result<(), Error> {
    let mut reader = FragmentReader::new(
        Limits {
            work: 0,
            ..Limits::default()
        },
        4,
        1 << 20,
    );
    let mut bytes = 0;
    let body = [b'a'; 1024];
    for mut chunk in [b"\"".as_slice()]
        .into_iter()
        .chain(std::iter::repeat_n(body.as_slice(), 512))
        .chain([br#"\t""#.as_slice()])
    {
        while let Some(part) = reader.next_fragment(&mut chunk)? {
            if let Fragment::Text(s) = part {
                bytes += s.len();
            }
        }
    }
    assert_eq!(reader.finish()?, None);
    assert_eq!(bytes, (512 << 10) + 1);
    assert_eq!(reader.retained_bytes(), 0);
    Ok(())
}

#[test]
fn fragmented_values_respect_key_policies_and_event_order() -> Result<(), Error> {
    let mut output = String::new();
    let options = Options {
        redact: &["hide"],
        ..Options::default()
    };
    let mut writer = Writer::compact(&mut output, options);
    writer.event(&Event::BeginObject)?;
    writer.key("hide")?;
    writer.fragment(&Fragment::BeginString)?;
    writer.fragment(&Fragment::Text("private"))?;
    writer.fragment(&Fragment::EndString)?;
    writer.key("show")?;
    writer.string("public")?;
    writer.event(&Event::EndObject)?;
    writer.finish()?;
    assert_eq!(output, r#"{"hide":"[redacted]","show":"public"}"#);
    for policy in [options, Options::sorted()] {
        let mut writer = Writer::new(&mut output, policy);
        writer.event(&Event::BeginObject)?;
        assert_eq!(
            writer.fragment(&Fragment::BeginKey).err().map(|e| e.kind),
            Some(Kind::Fragment)
        );
    }
    let mut writer = Writer::new(&mut output, Options::default());
    writer.fragment(&Fragment::BeginString)?;
    assert_eq!(
        writer.event(&Event::Null).err().map(|e| e.kind),
        Some(Kind::Syntax)
    );
    Ok(())
}

#[test]
fn partitions_preserve_offsets_and_validate_every_line() -> Result<(), Error> {
    let data = b"0\r\n[1,2]\nnull\n3";
    let limits = Limits {
        input: 5,
        ..Limits::default()
    };
    for workers in 1u8..=16 {
        let mut found = Vec::new();
        let mut count = 0;
        for (base, part) in JsonLines::partitions(
            data,
            NonZeroUsize::new(workers.into()).unwrap_or(NonZeroUsize::MIN),
        ) {
            count += 1;
            JsonLines::visit_records(part, base, limits, |start, r| {
                found.push((start, r.skip_value()?));
                Ok(())
            })?;
        }
        assert!(count <= workers);
        assert_eq!(found, [(0, "0"), (3, "[1,2]"), (9, "null"), (14, "3")]);
    }
    for (data, kind, offset) in [
        (b"0\n[1,]".as_slice(), Kind::Syntax, 15),
        (b"0\n\n", Kind::Syntax, 12),
        (b"0\n123456\n", Kind::Input, 17),
    ] {
        assert_eq!(
            JsonLines::visit_records(data, 10, limits, |_, _| Ok(())),
            Err(Error { kind, offset })
        );
    }
    Ok(())
}

#[cfg(all(feature = "std", not(target_family = "wasm")))]
#[test]
fn parallel_lines_report_the_first_failure_in_input_order() -> Result<(), Error> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let workers = NonZeroUsize::MIN.saturating_add(1);
    let sum = AtomicUsize::new(0);
    JsonLines::par_visit_records(
        b"0\n1\n2\n3",
        Limits::default(),
        workers,
        |offset, reader| {
            assert_eq!(reader.skip_value()?, (offset / 2).to_string());
            sum.fetch_add(offset, Ordering::Relaxed);
            Ok(())
        },
    )?;
    assert_eq!(sum.into_inner(), 12);
    assert_eq!(
        JsonLines::par_visit_records(
            b"0\n[1,]\n2\n?\n",
            Limits::default(),
            workers,
            |_, _| Ok(())
        ),
        Err(Error {
            kind: Kind::Syntax,
            offset: 5
        })
    );
    Ok(())
}
