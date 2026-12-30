// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Field grammar, byte recovery and bounded operations.

#![forbid(unsafe_code)]

use thin_rust_delimited::{
    Dialect, End, Endings, Error, Kind, Limits, LineForm, Mark, Null, Quote, Reader, StreamReader,
    Summary, Width, Writer, leading_mark, line_form, lines,
};
use thin_rust_error::{ErrorValue, ErrorVisitor, StructuredError};

#[derive(Default)]
struct Inspection {
    code: &'static str,
    fields: Vec<(&'static str, u128)>,
}

impl<'a> ErrorVisitor<'a> for Inspection {
    fn variant(&mut self, code: &'static str) {
        self.code = code;
    }

    fn value(&mut self, name: Option<&'static str>, value: ErrorValue<'a>) {
        if let ErrorValue::ByteCount(count) = value {
            self.fields.push((name.unwrap_or_default(), count));
        }
    }

    fn begin_list(&mut self, _: Option<&'static str>, _: usize) {}
    fn end_list(&mut self) {}
    fn begin_record(&mut self, _: Option<&'static str>, _: &'static str) {}
    fn end_record(&mut self) {}
}

#[test]
fn structured_refusals_keep_their_codes_and_byte_counts() {
    for (kind, code) in [
        (Kind::Dialect, "delimited-dialect"),
        (Kind::Mark, "delimited-mark"),
        (Kind::InputBytes, "delimited-input-bytes"),
        (Kind::Utf8, "delimited-utf8"),
        (Kind::Quote, "delimited-quote"),
        (Kind::Ending, "delimited-ending"),
        (Kind::Width, "delimited-width"),
        (Kind::Records, "delimited-records"),
        (Kind::Fields, "delimited-fields"),
        (Kind::RecordBytes, "delimited-record-bytes"),
        (Kind::FieldBytes, "delimited-field-bytes"),
        (Kind::Spelling, "delimited-spelling"),
        (Kind::Space { needed: 14 }, "delimited-space"),
        (Kind::Finished, "delimited-finished"),
        (Kind::Cancelled, "delimited-cancelled"),
    ] {
        let mut visitor = Inspection::default();
        Error { kind, offset: 7 }.visit(&mut visitor);
        assert_eq!(visitor.code, code);
        if code == "delimited-space" {
            assert_eq!(visitor.fields, [("offset", 7), ("needed", 14)]);
        } else {
            assert_eq!(visitor.fields, [("offset", 7)]);
        }
    }
}

#[test]
fn record_writers_keep_their_published_spellings() -> Result<(), Error> {
    let csv = Dialect {
        mark: Mark::Keep,
        ..Dialect::CSV
    };
    let tsv = Dialect {
        mark: Mark::Keep,
        ..Dialect::TSV
    };
    // RFC 4180 and LPG use the same choices. SSSOM uses tabs, SPARQL
    // ends in CRLF and CSVW quotes every field.
    for (dialect, end, quote, record, empty) in [
        (
            csv,
            End::Lf,
            Quote::Minimal,
            "a,\"b,c\",d\te,\"f\"\"g\",\n",
            "\"\"\n",
        ),
        (
            tsv,
            End::Lf,
            Quote::Minimal,
            "a\tb,c\t\"d\te\"\t\"f\"\"g\"\t\n",
            "\"\"\n",
        ),
        (
            csv,
            End::CrLf,
            Quote::Minimal,
            "a,\"b,c\",d\te,\"f\"\"g\",\r\n",
            "\"\"\r\n",
        ),
        (
            csv,
            End::Lf,
            Quote::Always,
            "\"a\",\"b,c\",\"d\te\",\"f\"\"g\",\"\"\n",
            "\"\"\n",
        ),
    ] {
        let mut writer = Writer::new(dialect)?;
        let mut out = [0; 64];
        let mut at = 0;
        for text in ["a", "b,c", "d\te", "f\"g"] {
            at += writer.write(Some(text), quote, End::Delimiter, &mut out[at..])?;
        }
        at += writer.write(Some(""), quote, end, &mut out[at..])?;
        assert_eq!(&out[..at], record.as_bytes());
        let n = writer.write(Some(""), Quote::Always, end, &mut out)?;
        assert_eq!(&out[..n], empty.as_bytes());
    }
    Ok(())
}

fn read(input: &[u8], d: Dialect, limits: Limits, width: Width) -> Result<Option<Summary>, Error> {
    let mut reader = Reader::new(input, d, limits, width)?;
    while reader.summary().is_none() {
        if let Err(error) = reader.next_field() {
            assert_eq!(reader.summary(), None);
            assert_eq!(reader.next_field().err(), Some(error));
            return Err(error);
        }
    }
    assert!(reader.next_field()?.is_none());
    Ok(reader.summary())
}

#[test]
fn replay_spelling_ranges_and_values() -> Result<(), Error> {
    let input = b"a,\"b\"\r\n\"c\"\"d\",\n\"\",e";
    let mut reader = Reader::new(input, Dialect::CSV, Limits::UNBOUNDED, Width::First)?;
    let mut writer = Writer::new(Dialect::CSV)?;
    let mut scratch = [0; 3];
    let mut out = [0; 19];
    let mut at = 0;
    for (range, text, quoted, end) in [
        (0..1, "a", false, End::Delimiter),
        (2..5, "b", true, End::CrLf),
        (7..13, "c\"d", true, End::Delimiter),
        (14..14, "", false, End::Lf),
        (15..17, "", true, End::Delimiter),
        (18..19, "e", false, End::Eof),
    ] {
        assert!(reader.summary().is_none());
        let field = reader.next_field()?.ok_or(Error {
            kind: Kind::Finished,
            offset: at,
        })?;
        assert_eq!(field.range(), range);
        assert_eq!(field.raw().as_bytes(), &input[range]);
        assert_eq!(
            (field.quoted(), field.end(), field.len()),
            (quoted, end, text.len())
        );
        assert_eq!(field.decode(&mut scratch)?, Some(text));
        let quote = if field.quoted() {
            Quote::Always
        } else {
            Quote::Bare
        };
        at += writer.write(
            field.decode(&mut scratch)?,
            quote,
            field.end(),
            &mut out[at..],
        )?;
    }
    assert_eq!(&out[..at], input);
    assert_eq!(
        reader.summary(),
        Some(Summary {
            records: 3,
            width: Some(2)
        })
    );
    Ok(())
}

#[test]
fn grammar_errors_point_into_original_bytes() {
    for (input, kind, offset) in [
        (&b"\xef\xbb\xbfhi"[..], Kind::Mark, 0),
        (b"a\rb", Kind::Ending, 1),
        (b"a\"b", Kind::Quote, 1),
        (b"\"x\"z", Kind::Quote, 3),
        (b"\"x\"\"", Kind::Quote, 4),
        (b"a,\"\xff\"", Kind::Utf8, 3),
        (b"a\nb,c", Kind::Width, 3),
        (b"a,b\nc", Kind::Width, 5),
    ] {
        assert_eq!(
            read(input, Dialect::CSV, Limits::UNBOUNDED, Width::First),
            Err(Error { kind, offset })
        );
    }
    for d in [
        Dialect {
            delimiter: b'"',
            ..Dialect::CSV
        },
        Dialect {
            quote: b'\r',
            ..Dialect::CSV
        },
        Dialect {
            null: Null::Marker(b','),
            ..Dialect::CSV
        },
        Dialect {
            delimiter: 128,
            ..Dialect::CSV
        },
    ] {
        assert_eq!(
            Writer::new(d).err(),
            Some(Error {
                kind: Kind::Dialect,
                offset: 0
            })
        );
        assert_eq!(
            Reader::new(b"", d, Limits::UNBOUNDED, Width::First).err(),
            Writer::new(d).err()
        );
    }
    for (endings, input) in [(Endings::CrLf, &b"\n"[..]), (Endings::Lf, b"\r\n")] {
        assert_eq!(
            read(
                input,
                Dialect {
                    endings,
                    ..Dialect::CSV
                },
                Limits::UNBOUNDED,
                Width::Any
            ),
            Err(Error {
                kind: Kind::Ending,
                offset: 0
            })
        );
    }
}

#[test]
fn mark_controls_preserve_offsets_and_present_text() -> Result<(), Error> {
    let input = "\u{feff}a\rb\n";
    let mut reader = Reader::new(
        input.as_bytes(),
        Dialect::PERMISSIVE,
        Limits::UNBOUNDED,
        Width::First,
    )?;
    assert_eq!(
        reader.next_field()?.map(|f| (f.range(), f.end(), f.raw())),
        Some((3..4, End::Cr, "a"))
    );
    let keep = Dialect {
        mark: Mark::Keep,
        ..Dialect::PERMISSIVE
    };
    let mut reader = Reader::new(input.as_bytes(), keep, Limits::UNBOUNDED, Width::First)?;
    assert_eq!(reader.next_field()?.map(|f| f.raw()), Some("\u{feff}a"));
    for (dialect, expected) in [(keep, "\u{feff}a\n"), (Dialect::CSV, "\"\u{feff}a\"\n")] {
        let mut out = [0; 12];
        let n =
            Writer::new(dialect)?.write(Some("\u{feff}a"), Quote::Minimal, End::Lf, &mut out)?;
        assert_eq!(&out[..n], expected.as_bytes());
    }
    Ok(())
}

#[test]
fn null_and_empty_are_distinct_even_with_custom_controls() -> Result<(), Error> {
    for (null, marker, expected) in [
        (Null::Empty, "", ";'';'é;''\r\n'\n"),
        (Null::Marker(b'~'), "~", "~;'~';'é;''\r\n'\n"),
    ] {
        let d = Dialect {
            delimiter: b';',
            quote: b'\'',
            null,
            ..Dialect::CSV
        };
        let mut reader = Reader::new(expected.as_bytes(), d, Limits::UNBOUNDED, Width::Fixed(3))?;
        let mut writer = Writer::new(d)?;
        let mut out = [0; 32];
        let mut at = 0;
        for value in [None, Some(marker), Some("é;'\r\n")] {
            let field = reader.next_field()?.ok_or(Error {
                kind: Kind::Finished,
                offset: at,
            })?;
            assert_eq!(field.is_null(), value.is_none());
            let mut scratch = [0; 6];
            assert_eq!(field.decode(&mut scratch)?, value);
            at += writer.write(value, Quote::Minimal, field.end(), &mut out[at..])?;
        }
        assert_eq!(&out[..at], expected.as_bytes());
    }
    Ok(())
}

#[test]
fn ceilings_count_raw_bytes_including_quotes_and_internal_separators() {
    let exact = Limits {
        records: 2,
        fields: 2,
        record_bytes: 7,
        field_bytes: 5,
    };
    let input = b",\r\na,\"a\"\"\"\r\n";
    assert_eq!(
        read(input, Dialect::CSV, exact, Width::First),
        Ok(Some(Summary {
            records: 2,
            width: Some(2)
        }))
    );
    for (limits, kind, offset) in [
        (
            Limits {
                records: 1,
                ..exact
            },
            Kind::Records,
            3,
        ),
        (Limits { fields: 1, ..exact }, Kind::Fields, 1),
        (
            Limits {
                record_bytes: 6,
                ..exact
            },
            Kind::RecordBytes,
            9,
        ),
        (
            Limits {
                record_bytes: 1,
                ..exact
            },
            Kind::RecordBytes,
            4,
        ),
        (
            Limits {
                field_bytes: 4,
                ..exact
            },
            Kind::FieldBytes,
            9,
        ),
        (
            Limits {
                field_bytes: 3,
                ..exact
            },
            Kind::FieldBytes,
            8,
        ),
    ] {
        assert_eq!(
            read(input, Dialect::CSV, limits, Width::First),
            Err(Error { kind, offset })
        );
    }
    assert_eq!(
        read(
            b"\n",
            Dialect::CSV,
            Limits {
                field_bytes: 0,
                record_bytes: 0,
                ..exact
            },
            Width::Fixed(1)
        ),
        Ok(Some(Summary {
            records: 1,
            width: Some(1)
        }))
    );
}

#[test]
fn summaries_count_empty_and_unterminated_fields() {
    for (input, records, width) in [
        (&b""[..], 0, None),
        (b",", 1, Some(2)),
        (b"\r\n\n", 2, Some(1)),
        (b",\nx\n,y", 3, None),
    ] {
        assert_eq!(
            read(input, Dialect::CSV, Limits::UNBOUNDED, Width::Any),
            Ok(Some(Summary { records, width }))
        );
    }
    assert_eq!(
        read(b"a,", Dialect::CSV, Limits::UNBOUNDED, Width::Fixed(1)),
        Err(Error {
            kind: Kind::Width,
            offset: 1
        })
    );
}

#[test]
fn short_destinations_and_ambiguous_spellings_leave_state_intact() -> Result<(), Error> {
    let mut reader = Reader::new(b"\"x\"\"y\"", Dialect::CSV, Limits::UNBOUNDED, Width::First)?;
    let field = reader.next_field()?.ok_or(Error {
        kind: Kind::Finished,
        offset: 0,
    })?;
    assert_eq!(field.scratch_len(), 3);
    let mut out = [1; 6];
    assert_eq!(
        field.decode(&mut out[..2]),
        Err(Error {
            kind: Kind::Space { needed: 3 },
            offset: 2
        })
    );
    let mut writer = Writer::new(Dialect::PERMISSIVE)?;
    for (value, quote) in [
        (Some("a,b"), Quote::Bare),
        (Some(""), Quote::Bare),
        (None, Quote::Minimal),
    ] {
        assert_eq!(
            writer.write(value, quote, End::Eof, &mut out),
            Err(Error {
                kind: Kind::Spelling,
                offset: 0
            })
        );
    }
    assert_eq!(
        writer.write(Some("x\"y"), Quote::Minimal, End::Eof, &mut out[..5]),
        Err(Error {
            kind: Kind::Space { needed: 6 },
            offset: 5
        })
    );
    assert_eq!(out, [1; 6]);
    assert_eq!(writer.write(Some("x"), Quote::Bare, End::Cr, &mut out)?, 2);
    assert_eq!(
        writer.write(Some(""), Quote::Bare, End::Lf, &mut out),
        Err(Error {
            kind: Kind::Spelling,
            offset: 0
        })
    );
    let n = writer.write(Some(""), Quote::Minimal, End::Lf, &mut out)?;
    assert_eq!(&out[..n], b"\"\"\n");
    assert_eq!(
        writer.write(Some("x\"y"), Quote::Minimal, End::Eof, &mut out)?,
        6
    );
    assert_eq!(&out, b"\"x\"\"y\"");
    assert_eq!(
        writer.write(Some("x"), Quote::Bare, End::Lf, &mut out),
        Err(Error {
            kind: Kind::Finished,
            offset: 0
        })
    );
    Ok(())
}

#[test]
fn doubled_quote_straddles_a_scan_boundary() -> Result<(), Error> {
    let prefix = "x".repeat(32_767);
    let input = format!("\"{prefix}\"\"y\"\n");
    let mut reader = Reader::new(
        input.as_bytes(),
        Dialect::CSV,
        Limits::UNBOUNDED,
        Width::First,
    )?;
    let field = reader.next_field()?.ok_or(Error {
        kind: Kind::Finished,
        offset: 0,
    })?;
    let mut space = vec![0; field.scratch_len()];
    let expected = format!("{prefix}\"y");
    assert_eq!(field.decode(&mut space)?, Some(expected.as_str()));
    assert_eq!(field.end(), End::Lf);
    Ok(())
}

#[test]
fn a_control_is_found_at_every_offset_past_near_misses() -> Result<(), Error> {
    // Tabs and other low bytes are text here, though a block search stops at them.
    let filler = b"a\t\x0bb\0\x0cc";
    for len in 0..=100 {
        let text: Vec<u8> = (0..len).map(|i| filler[i * i % filler.len()]).collect();
        for (open, close) in [
            ("", ","),
            ("", "\n"),
            ("", "\r\n"),
            ("\"", "\","),
            ("\"", "\"\n"),
        ] {
            let mut input = open.as_bytes().to_vec();
            input.extend(&text);
            input.extend(close.as_bytes());
            input.extend([b'z'; 40]);
            let mut reader = Reader::new(&input, Dialect::CSV, Limits::UNBOUNDED, Width::Any)?;
            let field = reader.next_field()?.expect("a first field");
            let value = field.decode(&mut [])?.expect("text");
            assert_eq!(value.as_bytes(), text, "{len} {close:?}");
            let rest = reader.next_field()?.expect("a second field");
            assert_eq!((rest.raw().len(), rest.end()), (40, End::Eof));
        }
        let mut input = text;
        input.extend(b"\"x");
        let mut reader = Reader::new(&input, Dialect::CSV, Limits::UNBOUNDED, Width::Any)?;
        // Alone at the start, the quote opens a field that never closes.
        let offset = if len == 0 { 2 } else { len };
        let kind = Kind::Quote;
        assert_eq!(reader.next_field().err(), Some(Error { kind, offset }));
    }
    Ok(())
}

#[test]
fn cancellation_inside_a_long_field_precedes_destination_changes() -> Result<(), Error> {
    let text = "x".repeat(65_537);
    let mut reader = Reader::new(text.as_bytes(), Dialect::CSV, Limits::UNBOUNDED, Width::Any)?;
    let mut calls = 0;
    let stop = || {
        calls += 1;
        calls == 2
    };
    assert!(
        matches!(reader.next_with(stop), Err(Error { kind: Kind::Cancelled, offset }) if offset > 0 && offset < text.len())
    );
    let mut out = [9; 2];
    calls = 0;
    let mut writer = Writer::new(Dialect::CSV)?;
    assert_eq!(
        writer.write_with(Some(&text), Quote::Minimal, End::Eof, &mut out, || {
            calls += 1;
            calls == 2
        }),
        Err(Error {
            kind: Kind::Cancelled,
            offset: 0
        })
    );
    assert_eq!(out, [9; 2]);
    assert_eq!(writer.write(Some("y"), Quote::Bare, End::Lf, &mut out)?, 2);
    Ok(())
}

#[test]
fn plain_lines_keep_every_byte() -> Result<(), Error> {
    assert!(
        lines("a\r\nb\nc", b'\n')?
            .map(|l| (l.range, l.value, l.ending))
            .eq([
                (0..3, "a\r\n", "\r\n"),
                (3..5, "b\n", "\n"),
                (5..6, "c", "")
            ])
    );
    let input = "\u{feff}α||";
    assert!(leading_mark(input));
    assert!(
        lines(input, b'|')?
            .map(|l| (l.range, l.value))
            .eq([(0..6, "\u{feff}α|"), (6..7, "|")])
    );
    assert_eq!(lines("", b'\n')?.count(), 0);
    assert_eq!(
        lines("x", 128).err(),
        Some(Error {
            kind: Kind::Dialect,
            offset: 0
        })
    );
    for (text, form) in [
        ("", LineForm::Empty),
        ("|", LineForm::Terminated),
        ("x", LineForm::Unterminated),
        ("x|y|", LineForm::SeparatorInside),
    ] {
        assert_eq!(line_form(text, b'|')?, form);
    }
    Ok(())
}

#[test]
fn chunk_boundaries_preserve_refusals_and_width() -> Result<(), Error> {
    let all = Limits::UNBOUNDED;
    for (input, limits) in [
        (&b"\xef\xbb\xbfno"[..], all),
        (b"\xef\xbb", all),
        (b"a,b\r\nc\r", all),
        (b"a,b\nq,", Limits { fields: 1, ..all }),
        (b"a,b\nc", all),
        (b"a,b\nc,", Limits { records: 1, ..all }),
        (b"\xff,\"x\"", all),
        (b"\xff\"x", all),
        (
            b"\"a\"\"b\"",
            Limits {
                field_bytes: 3,
                ..all
            },
        ),
        (
            b"x,y,z",
            Limits {
                record_bytes: 3,
                ..all
            },
        ),
        (
            b"\n\n",
            Limits {
                field_bytes: 0,
                ..all
            },
        ),
        (b"a,\r\n,b", all),
    ] {
        let expected = read(input, Dialect::CSV, limits, Width::First);
        for at in 0..=input.len() {
            let mut storage = [0; 8];
            let mut reader = StreamReader::new(Dialect::CSV, limits, Width::First, &mut storage)?;
            let result = reader
                .feed(&input[..at], |_| {})
                .and_then(|()| reader.feed(&input[at..], |_| {}))
                .and_then(|()| reader.finish(|_| {}));
            assert_eq!(result.map(Some), expected, "{input:?} at {at}");
        }
    }
    Ok(())
}

#[test]
fn complete_fields_borrow_and_partial_fields_use_only_supplied_space() -> Result<(), Error> {
    let mut space = [0; 2];
    let mut reader = StreamReader::new(Dialect::CSV, Limits::UNBOUNDED, Width::Any, &mut space)?;
    let input = b"whole,ab";
    reader.feed(input, |field| {
        assert_eq!(field.raw().as_ptr(), input.as_ptr());
    })?;
    let error = Error {
        kind: Kind::Space { needed: 3 },
        offset: 8,
    };
    assert_eq!(reader.feed(b"c,", |_| unreachable!()), Err(error));
    assert_eq!(reader.finish(|_| unreachable!()), Err(error));

    let mut scratch = vec![0; 32 * 1024];
    let mut reader = StreamReader::new(Dialect::CSV, Limits::UNBOUNDED, Width::Any, &mut scratch)?;
    let block = [b'a'; 1024];
    for _ in 0..32 {
        reader.feed(&block, |_| unreachable!())?;
    }
    assert_eq!(
        reader.feed_with(b"a", |_| unreachable!(), || true),
        Err(Error {
            kind: Kind::Cancelled,
            offset: 32 * 1024
        })
    );
    Ok(())
}
