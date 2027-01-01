// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! What holds for the JSON readers on any bytes. The fuzz target and the corpus
//! test both call it.

use thin_rust_json::{Error, Limits, Options, Reader, StreamReader, format, validate};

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

/// A reading is the same when it is repeated and for every width of its chunks. The
/// reader of a whole document accepts the same documents with the same events.
/// Accepted text is written within the output limit, and its compact form is written
/// as it stands.
///
/// # Panics
///
/// Panics when one of these does not hold.
pub fn check(data: &[u8]) {
    let (events, refusal) = whole(data);
    assert_eq!((&events, &refusal), (&whole(data).0, &whole(data).1));
    assert_eq!(validate(data, LIMITS).is_ok(), refusal.is_none());

    let stream = chunked(data, 1);
    for width in [2, 7, 64, data.len().max(1)] {
        assert_eq!(chunked(data, width), stream, "chunks of {width}");
    }
    assert_eq!(
        stream.1.is_none(),
        refusal.is_none(),
        "{refusal:?} {:?}",
        stream.1
    );

    let options = Options {
        limits: LIMITS,
        ..Options::default()
    };
    if refusal.is_none() {
        assert_eq!(stream.0, events);
        if let Ok(text) = format(data, options) {
            assert!(text.len() <= LIMITS.output);
            assert_eq!(format(text.as_str(), options).as_deref(), Ok(text.as_str()));
        }
    } else {
        assert!(
            format(data, options).is_err(),
            "a refused document was written"
        );
    }
}
