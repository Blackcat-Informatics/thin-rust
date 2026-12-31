// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Tests of the reader and the writer through the public interface: events,
//! errors, the rules on names, limits, layout, whole documents and damaged ones.
//! The documents were written for these tests. The expected results follow
//! TOML 1.1, and RFC 3339 for the days of a month. For limits, layout and the
//! points that TOML leaves open, they follow the README of this crate.
#![forbid(unsafe_code)]

mod corpus;
mod errors;
mod events;
mod limits;
mod mutation;
mod scratch;
mod tables;
mod writer;

use thin_rust_toml::{
    Event, Form, Kind, Limit, Located, Place, ReadError, ReadLimits, Reader, ScalarKind,
    WriteError, WriteLimits, Writer,
};

/// Limits that no test input reaches. A test of a limit lowers the field that it
/// needs.
const READ: ReadLimits = ReadLimits {
    input_bytes: u64::MAX,
    scalar_bytes: u64::MAX,
    depth: u64::MAX,
    events: u64::MAX,
    retained_bytes: u64::MAX,
};
const WRITE: WriteLimits = WriteLimits {
    depth: u64::MAX,
    events: u64::MAX,
    retained_bytes: u64::MAX,
    output_bytes: u64::MAX,
};

/// Read to the end or to the first error. Check what holds for every input: the
/// source text of an event is its range, and the last answer stays.
fn read(input: &[u8], limits: ReadLimits) -> (Vec<Located<'_>>, Option<ReadError>) {
    let mut reader = Reader::new(input, limits);
    let mut events: Vec<Located<'_>> = Vec::new();
    loop {
        match reader.next_event() {
            Ok(Some(located)) => {
                let source = &input[located.start..located.end];
                match located.event {
                    Event::Comment(text)
                    | Event::KeySegment { source: text, .. }
                    | Event::Scalar { source: text, .. } => assert_eq!(text.as_bytes(), source),
                    _ => {}
                }
                let previous = events.last().map_or(0, |event| event.start);
                assert!(located.start >= previous, "a start before {previous}");
                events.push(located);
            }
            Ok(None) => {
                assert_eq!(reader.next_event(), Ok(None));
                return (events, None);
            }
            Err(error) => {
                assert_eq!(reader.next_event(), Err(error));
                return (events, Some(error));
            }
        }
    }
}

/// The events of a valid document.
fn accepted(input: &str) -> Vec<Located<'_>> {
    let (events, error) = read(input.as_bytes(), READ);
    assert_eq!(error, None, "in {input:?}");
    events
}

/// An event as its name, its range and its decoded text.
fn show(located: &Located<'_>) -> String {
    let name = match located.event {
        Event::Comment(_) => "comment",
        Event::TableHeader => "table",
        Event::ArrayTableHeader => "array-table",
        Event::HeaderEnd => "header-end",
        Event::KeyValue => "pair",
        Event::KeySegment { form, .. } => match form {
            Form::Bare => "bare",
            Form::Basic => "basic",
            Form::Literal => "literal",
        },
        Event::ArrayStart => "[",
        Event::ArrayEnd => "]",
        Event::InlineTableStart => "{",
        Event::InlineTableEnd => "}",
        Event::Scalar { kind, .. } => match kind {
            ScalarKind::BasicString => "basic-string",
            ScalarKind::MultiLineBasicString => "long-basic-string",
            ScalarKind::LiteralString => "literal-string",
            ScalarKind::MultiLineLiteralString => "long-literal-string",
            ScalarKind::Integer => "integer",
            ScalarKind::Float => "float",
            ScalarKind::Boolean => "boolean",
            ScalarKind::OffsetDateTime => "offset-date-time",
            ScalarKind::LocalDateTime => "local-date-time",
            ScalarKind::LocalDate => "local-date",
            ScalarKind::LocalTime => "local-time",
        },
    };
    let text = located
        .text
        .as_ref()
        .map_or_else(String::new, |text| format!(" {text:?}"));
    format!("{name} {}..{}{text}", located.start, located.end)
}

fn error(kind: Kind, offset: usize, line: usize, column: usize) -> ReadError {
    ReadError {
        kind,
        offset,
        place: Some(Place { line, column }),
    }
}

const fn over(limit: Limit, attempted: u64) -> Kind {
    Kind::Limit { limit, attempted }
}

/// Write events until one is refused, and then finish. The refusal must stay
/// and leave the output as it was.
fn write(events: &[Event<'_>], limits: WriteLimits) -> (String, Result<(), WriteError>) {
    let mut out = String::new();
    let mut accepted = 0;
    let mut refused = Ok(());
    for upto in 0..2 {
        // The second pass stops before the refused event, to compare the output.
        let mut text = String::new();
        let mut writer = Writer::new(&mut text, limits);
        let count = if upto == 0 { events.len() } else { accepted };
        for &event in &events[..count] {
            if let Err(error) = writer.event(event) {
                assert_eq!(writer.event(Event::KeyValue), Err(error));
                assert_eq!(writer.event(event), Err(error));
                refused = Err(error);
                break;
            }
            accepted += usize::from(upto == 0);
        }
        let end = writer.finish();
        if upto == 0 {
            if refused.is_ok() {
                refused = end;
            } else {
                assert_eq!(end, refused);
            }
            out = text;
        } else {
            assert_eq!(text, out, "a refused event wrote something");
        }
    }
    (out, refused)
}

/// Write the events of a valid document, read them back and write them again.
fn round_trip(input: &str) -> String {
    let first = accepted(input);
    let plain = |events: &[Located<'_>]| -> Vec<_> {
        events
            .iter()
            .map(|located| (located.event, located.text.clone()))
            .map(|(event, text)| (format!("{event:?}"), text.map(String::from)))
            .collect()
    };
    let events: Vec<_> = first.iter().map(|located| located.event).collect();
    let (out, result) = write(&events, WRITE);
    assert_eq!(result, Ok(()), "writing {input:?}");
    let second = accepted(&out);
    assert_eq!(plain(&first), plain(&second), "{input:?} became {out:?}");
    let events: Vec<_> = second.iter().map(|located| located.event).collect();
    assert_eq!(write(&events, WRITE), (out.clone(), Ok(())));
    out
}
