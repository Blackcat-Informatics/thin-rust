// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Replay original bytes on a fixed-size destination. Check failure offsets
//! in the same program on native targets and `wasm32-unknown-unknown`.

#![forbid(unsafe_code)]

use thin_rust_delimited::{
    Dialect, End, Error, Kind, Limits, Quote, Reader, Summary, Width, Writer, lines,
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
}
