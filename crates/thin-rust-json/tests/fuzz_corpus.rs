// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The deterministic corpus of the fuzz target, run by the ordinary gate. A
//! document cut short is refused. An altered document gives one verdict and one
//! text from the borrowed reader and from the stream reader at a split, and a
//! refused format leaves its output as it was. No read panics.

#![forbid(unsafe_code)]

use thin_rust_json::{Error, Formatter, Limits, Options, Reader, StreamReader, Writer, validate};

const LIMITS: Limits = Limits {
    input: 1 << 12,
    output: 1 << 14,
    depth: 16,
    work: 1 << 12,
};

/// Documents that cover nesting, escapes with a surrogate pair, every literal,
/// each part of a number and insignificant whitespace.
const DOCUMENTS: [&str; 3] = [
    r#"{"b":[1,-0.25e+3,true,false,null],"a":{"":[]}}"#,
    r#"["\ud83d\udc08\n\"\\\u0041", "é🐈", {}]"#,
    " [ 10 , { \"k\" : \"v\" } ]\r\n\t",
];

fn ordered() -> Options<'static> {
    Options {
        limits: LIMITS,
        ..Options::default()
    }
}

fn borrowed(input: &[u8]) -> Result<String, Error> {
    let mut text = String::new();
    let mut writer = Writer::compact(&mut text, ordered());
    let mut reader = Reader::new(input, LIMITS)?;
    while let Some(event) = reader.next_event()? {
        writer.event(&event)?;
    }
    reader.finish()?;
    writer.finish()?;
    Ok(text)
}

fn streamed(input: &[u8], at: usize) -> Result<String, Error> {
    let mut text = String::new();
    let mut writer = Writer::compact(&mut text, ordered());
    let mut reader = StreamReader::new(LIMITS, LIMITS.input);
    reader.visit_chunk(&input[..at], |event| writer.event(&event))?;
    reader.visit_chunk(&input[at..], |event| writer.event(&event))?;
    if let Some(event) = reader.finish()? {
        writer.event(&event)?;
    }
    writer.finish()?;
    Ok(text)
}

#[test]
fn a_document_cut_short_is_refused_at_every_byte() {
    for document in DOCUMENTS {
        let bytes = document.as_bytes();
        assert_eq!(validate(bytes, LIMITS), Ok(document));
        for cut in 0..document.trim_end().len() {
            assert!(
                validate(&bytes[..cut], LIMITS).is_err(),
                "{document} cut at {cut}"
            );
            assert!(streamed(&bytes[..cut], cut / 2).is_err());
        }
    }
}

#[test]
fn an_altered_document_gives_one_verdict_and_a_refusal_restores_the_output() {
    let sorted = Options {
        limits: LIMITS,
        ..Options::sorted()
    };
    for document in DOCUMENTS {
        for bit in 0..document.len() * 8 {
            let mut altered = document.as_bytes().to_vec();
            altered[bit / 8] ^= 1 << (bit % 8);
            let text = borrowed(&altered);
            assert_eq!(text.is_ok(), validate(&altered, LIMITS).is_ok());
            assert_eq!(
                text.as_ref().ok(),
                streamed(&altered, bit / 8).as_ref().ok(),
                "{document} bit {bit}"
            );
            let mut out = String::from("+");
            if Formatter::default()
                .format_into(&altered, sorted, &mut out)
                .is_ok()
            {
                assert!(text.is_ok(), "{document} bit {bit}");
            } else {
                assert_eq!(out, "+", "{document} bit {bit}");
            }
        }
    }
}
