// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Replay original bytes on a fixed-size destination. Check failure offsets
//! in the same program on native targets and `wasm32-unknown-unknown`.

#![forbid(unsafe_code)]

use thin_rust_delimited::{
    Dialect, End, Error, FragmentReader, Kind, Limits, Quote, Reader, StreamReader, Summary,
    VisitError, Width, Writer, lines,
};

fn replay(input: &[u8], dialect: Dialect) -> Result<(), Error> {
    let mut reader = Reader::new(input, dialect, Limits::UNBOUNDED, Width::First)?;
    let mut writer = Writer::new(dialect)?;
    let mut output = [0; 32];
    let mut scratch = [0; 3];
    let mut used = 0;
    while let Some(field) = reader.next_field()? {
        let quoting = if field.quoted() {
            Quote::Always
        } else {
            Quote::Bare
        };
        let value = field.decode(&mut scratch)?;
        used += writer.write(value, quoting, field.end(), &mut output[used..])?;
    }
    assert_eq!(
        reader.summary(),
        Some(Summary {
            records: 3,
            width: Some(2)
        })
    );
    assert_eq!(&output[..used], input);
    Ok(())
}

/// Compare each delivered field to the slice reader, including its original
/// range and any unescaping, for every possible boundary between two chunks.
fn splits(input: &[u8], dialect: Dialect) -> Result<(), Error> {
    for at in 0..=input.len() {
        let mut space = [0; 16];
        let mut stream = StreamReader::new(dialect, Limits::UNBOUNDED, Width::First, &mut space)?;
        let mut reader = Reader::new(input, dialect, Limits::UNBOUNDED, Width::First)?;
        let mut visit = |field: thin_rust_delimited::Field<'_>| {
            let Ok(Some(expected)) = reader.next_field() else {
                unreachable!("one more field")
            };
            assert_eq!(field.range(), expected.range());
            assert_eq!(field.raw(), expected.raw());
            assert_eq!(field.quoted(), expected.quoted());
            assert_eq!(field.end(), expected.end());
            assert_eq!(field.decode(&mut [0; 16]), expected.decode(&mut [0; 16]));
        };
        stream.feed(&input[..at], &mut visit)?;
        stream.feed(&[], &mut visit)?;
        stream.feed(&input[at..], &mut visit)?;
        let summary = stream.finish(visit)?;
        assert_eq!(reader.summary(), Some(summary));
    }
    Ok(())
}

fn streaming() -> Result<(), Error> {
    splits(
        "\u{feff}α,\"b\"\r\n\"c\"\"d\n\",\r\"\",".as_bytes(),
        Dialect::PERMISSIVE,
    )?;
    splits(b"\t\"x\t\"\r\ny\t", Dialect::TSV)?;
    let bad = b"a,\"b\"\"";
    for at in 0..=bad.len() {
        let mut space = [0; 4];
        let mut stream =
            StreamReader::new(Dialect::CSV, Limits::UNBOUNDED, Width::First, &mut space)?;
        stream.feed(&bad[..at], |_| {})?;
        stream.feed(&bad[at..], |_| {})?;
        assert_eq!(
            stream.finish(|_| {}),
            Err(Error {
                kind: Kind::Quote,
                offset: bad.len()
            })
        );
    }
    let mut writer = Writer::new(Dialect::CSV)?;
    let prepared = writer.prepare(Some("x\"y"), Quote::Minimal, End::Eof, || false)?;
    let mut accepted = 0;
    let refused = prepared.try_emit(|part| {
        if accepted >= 3 {
            return Err(accepted);
        }
        accepted += part.len();
        Ok(())
    });
    assert_eq!(refused, Err(3));
    let mut out = [0; 6];
    writer.write(Some("x\"y"), Quote::Minimal, End::Eof, &mut out)?;
    assert_eq!(&out, b"\"x\"\"y\"");
    Ok(())
}

/// Only the first mark is stripped. The one inside quotes is text.
fn fragments() -> Result<(), VisitError<()>> {
    let input = "\u{feff}\"\u{feff}\"\"é\"\r\n".as_bytes();
    let mut reader = FragmentReader::new(Dialect::PERMISSIVE, Limits::UNBOUNDED, Width::First)?;
    let mut at = 3;
    let mut text = "\u{feff}\"é".bytes();
    let mut visit = |part: thin_rust_delimited::Fragment<'_>| {
        assert_eq!(part.range().start, at);
        assert_eq!(part.raw().as_bytes(), &input[part.range()]);
        at = part.range().end;
        for byte in part.text().bytes() {
            assert_eq!(text.next(), Some(byte));
        }
        Ok(())
    };
    for byte in input.chunks(1) {
        reader.feed(byte, &mut visit)?;
    }
    let summary = reader.finish(visit)?;
    assert_eq!((at, text.next()), (input.len() - 2, None));
    assert_eq!((summary.records, summary.width), (1, Some(1)));
    Ok(())
}

fn check() -> Result<(), Error> {
    replay(b"a,\"b\"\r\n\"c\"\"d\",\n\"\",e", Dialect::CSV)?;
    replay(b"a\t\"b\"\r\n\"c\"\"d\"\t\n\"\"\te", Dialect::TSV)?;
    let mut bad = Reader::new(b"a\rb", Dialect::CSV, Limits::UNBOUNDED, Width::First)?;
    assert_eq!(
        bad.next_field().err(),
        Some(Error {
            kind: Kind::Ending,
            offset: 1
        })
    );
    let mut writer = Writer::new(Dialect::CSV)?;
    assert_eq!(
        writer.write(Some("a,b"), Quote::Bare, End::Lf, &mut [0; 4]),
        Err(Error {
            kind: Kind::Spelling,
            offset: 0
        })
    );
    assert!(
        lines("a\r\nb\nc", b'\n')?
            .map(|line| (line.range, line.ending))
            .eq([(0..3, "\r\n"), (3..5, "\n"), (5..6, "")])
    );
    Ok(())
}

fn main() {
    assert_eq!(check(), Ok(()));
    assert_eq!(streaming(), Ok(()));
    assert_eq!(fragments(), Ok(()));
}
