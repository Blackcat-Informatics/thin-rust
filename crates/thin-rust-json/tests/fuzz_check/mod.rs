// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! What holds for the JSON readers on any bytes. The fuzz target and the corpus
//! test both call it.

use thin_rust_json::{Error, Formatter, Kind, Limits, Options, Reader, StreamReader, validate};

const LIMITS: Limits = Limits {
    input: 1 << 16,
    output: 1 << 18,
    depth: 32,
    work: 1 << 16,
};

/// The events before the end or the refusal, and the refusal.
type Reading = (Vec<String>, Option<Error>);

fn whole(data: &[u8]) -> Reading {
    let mut events = Vec::new();
    let mut reader = match Reader::new(data, LIMITS) {
        Ok(reader) => reader,
        Err(error) => return (events, Some(error)),
    };
    loop {
        match reader.next_event() {
            Ok(Some(event)) => events.push(format!("{event:?}")),
            Ok(None) => return (events, reader.finish().err()),
            Err(error) => return (events, Some(error)),
        }
    }
}

fn chunked(data: &[u8], width: usize) -> Reading {
    let mut events = Vec::new();
    let mut reader = StreamReader::new(LIMITS, LIMITS.input);
    for mut chunk in data.chunks(width) {
        loop {
            match reader.next_event(&mut chunk) {
                Ok(Some(event)) => events.push(format!("{event:?}")),
                Ok(None) => break,
                Err(error) => return (events, Some(error)),
            }
        }
    }
    match reader.finish() {
        Ok(last) => {
            events.extend(last.map(|event| format!("{event:?}")));
            (events, None)
        }
        Err(error) => (events, Some(error)),
    }
}

/// Writes the document after other text, which a refusal leaves alone.
fn written(data: &[u8], mut formatter: Formatter) -> Result<String, Kind> {
    let options = Options {
        limits: LIMITS,
        ..Options::default()
    };
    let mut out = String::from("before");
    match formatter.format_into(data, options, &mut out) {
        Ok(()) => {
            let text = out.split_off("before".len());
            assert_eq!(out, "before");
            assert!(text.len() <= LIMITS.output);
            Ok(text)
        }
        Err(error) => {
            assert_eq!(out, "before", "a refusal restores the output");
            Err(error.kind)
        }
    }
}

/// A reading is the same when it is repeated and for every width of its chunks. The
/// reader of a whole document accepts the same documents with the same events.
///
/// An accepted document has a compact form. Its indented form is refused only where it
/// exceeds the output limit. Either form is written again as it stands, unless it exceeds
/// the input limit. A refused document is not written, and every refusal leaves the
/// output as it was.
///
/// Input above its limit is refused by every reader. The reader of chunks can meet
/// another fault before the limit, so the refusals may differ.
///
/// # Panics
///
/// Panics when one of these does not hold.
pub fn check(data: &[u8]) {
    let (events, refusal) = whole(data);
    assert_eq!((&events, &refusal), (&whole(data).0, &whole(data).1));
    assert_eq!(validate(data, LIMITS).is_ok(), refusal.is_none());
    assert!(data.len() <= LIMITS.input || refusal.is_some());

    let stream = chunked(data, 1);
    for width in [2, 7, 64, data.len().max(1)] {
        let other = chunked(data, width);
        if data.len() <= LIMITS.input {
            assert_eq!(other, stream, "chunks of {width}");
        }
        assert_eq!(
            other.1.is_none(),
            refusal.is_none(),
            "{refusal:?} {:?}",
            other.1
        );
    }

    let compact = written(data, Formatter::default().compact());
    let indented = written(data, Formatter::default());
    if refusal.is_some() {
        assert!(compact.is_err() && indented.is_err());
        return;
    }
    assert_eq!(stream, (events, None));
    assert!(compact.is_ok(), "no compact form: {compact:?}");
    let text = compact.as_deref().unwrap_or_default();
    assert_eq!(
        written(text.as_bytes(), Formatter::default().compact()),
        compact
    );
    match &indented {
        // The indented form can be longer than the input limit.
        Ok(text) if text.len() <= LIMITS.input => {
            assert_eq!(written(text.as_bytes(), Formatter::default()), indented);
        }
        Ok(_) => {}
        Err(kind) => assert_eq!(*kind, Kind::Output),
    }
}
