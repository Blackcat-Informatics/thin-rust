// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Fragments join to the fields of the slice reader at every split, with the
//! same first refusal, and stop at the first failure.

#![forbid(unsafe_code)]

use std::ops::Range;
use thin_rust_delimited::{
    Dialect, End, Endings, Error, FragmentReader, Kind, Limits, Mark, Null, Reader, Summary,
    VisitError, Width,
};

#[derive(Clone, Debug, Default, Eq, PartialEq)]
struct Joined {
    raw: String,
    text: Option<String>,
    range: Range<usize>,
    quoted: bool,
    end: Option<End>,
}

type Outcome = (Vec<Joined>, Result<Summary, Error>);

fn whole(input: &[u8], d: Dialect, limits: Limits, width: Width) -> Outcome {
    let mut fields = Vec::new();
    let mut run = || {
        let mut reader = Reader::new(input, d, limits, width)?;
        while let Some(field) = reader.next_field()? {
            let mut scratch = vec![0; field.scratch_len()];
            fields.push(Joined {
                raw: field.raw().to_owned(),
                text: field.decode(&mut scratch)?.map(str::to_owned),
                range: field.range(),
                quoted: field.quoted(),
                end: Some(field.end()),
            });
        }
        Ok(reader.summary().unwrap_or_default())
    };
    let result = run();
    (fields, result)
}

/// Read `chunks`, join the fragments and check how they fit together.
fn joined<'a>(
    chunks: impl Iterator<Item = &'a [u8]>,
    d: Dialect,
    limits: Limits,
    width: Width,
) -> Outcome {
    let mut fields = Vec::new();
    let mut open: Option<Joined> = None;
    let run = || {
        let mut reader = FragmentReader::new(d, limits, width)?;
        let mut visit = |part: thin_rust_delimited::Fragment<'_>| {
            assert_eq!(part.is_first(), open.is_none());
            let mut field = open.take().unwrap_or_else(|| Joined {
                text: Some(String::new()),
                range: part.range().start..part.range().start,
                quoted: part.quoted(),
                ..Joined::default()
            });
            assert_eq!(part.range().start, field.range.end, "fragments adjoin");
            assert_eq!(part.quoted(), field.quoted);
            field.range.end = part.range().end;
            field.raw.push_str(part.raw());
            if part.is_null() {
                assert!(part.is_first() && part.end().is_some());
                field.text = None;
            } else if let Some(text) = &mut field.text {
                text.push_str(part.text());
            }
            field.end = part.end();
            if field.end.is_some() {
                fields.push(field);
            } else {
                assert_ne!(part.raw(), "", "only a last fragment is empty");
                open = Some(field);
            }
            Ok::<(), VisitError<()>>(())
        };
        for chunk in chunks {
            reader.feed(chunk, &mut visit).map_err(input_error)?;
        }
        reader.finish(&mut visit).map_err(input_error)
    };
    let result = run();
    (fields, result)
}

fn input_error<E: std::fmt::Debug>(error: VisitError<E>) -> Error {
    match error {
        VisitError::Input(error) => error,
        VisitError::Visitor(error) => unreachable!("the visitor accepts every fragment: {error:?}"),
    }
}

/// Split `input` after each byte whose bit is set in `cuts`.
fn split(input: &[u8], cuts: usize) -> impl Iterator<Item = &[u8]> {
    let ends = (1..=input.len()).filter(move |&i| i == input.len() || cuts >> (i - 1) & 1 == 1);
    ends.scan(0, move |start, end| {
        let chunk = &input[*start..end];
        *start = end;
        Some(chunk)
    })
}

#[test]
fn every_split_of_every_short_input_matches_the_slice_reader() {
    let marker = Dialect {
        null: Null::Marker(b'~'),
        endings: Endings::Any,
        ..Dialect::CSV
    };
    let empty = Dialect {
        null: Null::Empty,
        ..Dialect::CSV
    };
    let alphabet = *b"a,\"\r\n~\xc3\xa9";
    for len in 0..=4 {
        for code in 0..alphabet.len().pow(len) {
            let mut rest = code;
            let input: Vec<u8> = (0..len)
                .map(|_| {
                    let byte = alphabet[rest % alphabet.len()];
                    rest /= alphabet.len();
                    byte
                })
                .collect();
            for d in [marker, empty] {
                let expected = whole(&input, d, Limits::UNBOUNDED, Width::First);
                for cuts in 0..1 << input.len().saturating_sub(1) {
                    let found = joined(split(&input, cuts), d, Limits::UNBOUNDED, Width::First);
                    assert_eq!(found, expected, "{input:?} cuts {cuts:b}");
                }
            }
        }
    }
}

#[test]
fn marks_limits_and_long_characters_match_at_every_pair_of_splits() {
    let inputs: [&[u8]; 12] = [
        b"\xef\xbb\xbfab,\"c\"\n",
        b"\xef\xbb\xbf\xef\xbb\xbf,x",
        b"\xef\xbbx,y",
        b"\xef\xbb",
        "\"😀\"\"é\"\"\",😀\r\n~,\"~\"\r\n".as_bytes(),
        b"\"a\"\"\"\"b\",~~\r~,\n",
        b"\"a\xf0\x9f\",b",
        b"a\xf0\x9f\x98,b",
        b"\xffa,\"b\"",
        b"ab\xff\"c",
        b"\"\xff\"x",
        b"abc,\"de\"\"f\"\r\nab,c,d",
    ];
    for input in inputs {
        for mark in [Mark::Reject, Mark::Strip, Mark::Keep] {
            let d = Dialect {
                mark,
                endings: Endings::Any,
                null: Null::Marker(b'~'),
                ..Dialect::CSV
            };
            for (records, fields, record_bytes, field_bytes) in [
                (usize::MAX, usize::MAX, usize::MAX, usize::MAX),
                (1, usize::MAX, usize::MAX, usize::MAX),
                (usize::MAX, 1, usize::MAX, usize::MAX),
                (usize::MAX, usize::MAX, 4, usize::MAX),
                (usize::MAX, usize::MAX, usize::MAX, 3),
            ] {
                let limits = Limits {
                    records,
                    fields,
                    record_bytes,
                    field_bytes,
                };
                for width in [Width::First, Width::Any, Width::Fixed(2)] {
                    let expected = whole(input, d, limits, width);
                    for a in 0..=input.len() {
                        for b in a..=input.len() {
                            // Equal positions give empty chunks.
                            let chunks = [&input[..a], &input[a..b], &input[b..]];
                            let found = joined(chunks.into_iter(), d, limits, width);
                            assert_eq!(found, expected, "{input:?} at {a} and {b}");
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn a_failing_visitor_or_a_stop_ends_delivery() -> Result<(), Error> {
    let input = "é,\"a\"\"b\"\r\n~,\"\",x\n".as_bytes();
    let d = Dialect {
        null: Null::Marker(b'~'),
        ..Dialect::CSV
    };
    // Visit with one refusal, at a fragment or at a stop request.
    for size in 1..=input.len() {
        for by_stop in [false, true] {
            for refuse in 0.. {
                let mut reader = FragmentReader::new(d, Limits::UNBOUNDED, Width::Any)?;
                let (mut polls, mut visits, mut start) = (0, 0, 0);
                let mut failure = None;
                for chunk in input.chunks(size) {
                    let result = reader.feed_with(
                        chunk,
                        |part| {
                            start = part.range().start;
                            visits += 1;
                            if !by_stop && visits == refuse + 1 {
                                Err("full")
                            } else {
                                Ok(())
                            }
                        },
                        || {
                            polls += 1;
                            by_stop && polls == refuse + 1
                        },
                    );
                    if result.is_err() {
                        failure = result.err();
                        break;
                    }
                }
                let Some(failure) = failure else {
                    assert!(refuse > 0);
                    break;
                };
                let persistent = match failure {
                    VisitError::Visitor(error) => {
                        assert_eq!((by_stop, error), (false, "full"));
                        Error {
                            kind: Kind::Cancelled,
                            offset: start,
                        }
                    }
                    VisitError::Input(error) => {
                        assert_eq!((by_stop, error.kind), (true, Kind::Cancelled));
                        error
                    }
                };
                let again = reader.feed(b"x", |_| -> Result<(), ()> { unreachable!() });
                assert_eq!(again, Err(VisitError::Input(persistent)));
                let end = reader.finish(|_| -> Result<(), ()> { unreachable!() });
                assert_eq!(end, Err(VisitError::Input(persistent)));
            }
        }
    }
    Ok(())
}
