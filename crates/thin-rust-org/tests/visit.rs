// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The visitor gets the events that `parse` returns, in storage that serves one document
//! after the other.

#![forbid(unsafe_code)]

use thin_rust_byte_search as _;
use thin_rust_error as _;
use thin_rust_org::{Event, EventKind, Limits, OrgError, Reader, VisitError, parse};
use thin_rust_regex as _;
use thin_rust_testkit::prop::text::fragments;
use thin_rust_testkit::prop_test;

/// `TODO` twice, so an event names the first of the two.
const WORDS: [&str; 3] = ["TODO", "DONE", "TODO"];
const LIMITS: Limits = Limits {
    source_bytes: 1 << 16,
    occurrences: 10_000,
    heading_level: 64,
    task_words: 8,
    task_word_bytes: 16,
};

/// The events that the visitor got, and the result.
fn visit(reader: &mut Reader<'_>, source: &str) -> (Vec<Event>, Result<(), OrgError>) {
    let mut events = Vec::new();
    let result = reader.visit(source, |event| {
        events.push(event);
        Ok::<(), core::convert::Infallible>(())
    });
    let result = result.map_err(|error| match error {
        VisitError::Input(error) => error,
        VisitError::Visitor(never) => match never {},
    });
    (events, result)
}

const FRAGMENTS: &[&str] = &[
    "\n",
    " ",
    "* ",
    "** ",
    "*** ",
    "TODO ",
    "DONE ",
    "[#A] ",
    "x",
    " :a:",
    "DEADLINE: ",
    "<2024-01-01>",
    "<2024-01-01 +5q>",
    ":PROPERTIES:\n",
    ":A: b\n",
    ":END:\n",
    "#+begin_src\n",
    "#+end_src\n",
    "#+begin_quote\n",
    "- ",
    "[x] ",
    "[[a][b]]",
    "| ",
];

prop_test! {
    /// INVARIANT: a visit and `parse` agree on every event, parent and refusal, whatever
    /// the reader read, refused or stopped at before. The events before a refusal are the
    /// start of the source, each byte once.
    #[test]
    fn a_visit_gives_what_parse_gives(
        first in fragments(FRAGMENTS, 0..24),
        second in fragments(FRAGMENTS, 0..24),
        stop in 0..24_usize,
        occurrences in 0..24_usize,
    ) {
        for limits in [LIMITS, Limits { occurrences, heading_level: 2, ..LIMITS }] {
            let mut reader = Reader::new(&WORDS, limits).expect("the words fit");
            let mut calls = 0;
            // The first visit ends wherever the visitor, the source or a limit ends it.
            let first_end = reader.visit(&first, |_| {
                calls += 1;
                if calls > stop { Err(calls) } else { Ok(()) }
            });
            if let Err(VisitError::Visitor(at)) = first_end {
                assert_eq!((at, calls), (stop + 1, stop + 1));
            }
            let (events, result) = visit(&mut reader, &second);
            let mut end = 0;
            for event in &events {
                assert_eq!(event.range.start, end);
                end = event.range.end;
            }
            match parse(&second, &WORDS, limits) {
                Ok(list) => assert_eq!((events, result), (list, Ok(()))),
                Err(error) => assert_eq!(result, Err(error)),
            }
        }
    }
}

#[test]
fn a_parent_is_a_position_among_the_events_of_its_own_document() {
    let mut reader = Reader::new(&WORDS, LIMITS).expect("the words fit");
    for _ in 0..2 {
        let (events, result) = visit(&mut reader, "a\n** TODO b\n*** c\n* d\n** e\n");
        assert_eq!(result, Ok(()));
        let headings = events.iter().enumerate();
        let headings = headings.filter_map(|(at, event)| match event.kind {
            EventKind::Heading { level, parent, .. } => Some((at, level, parent)),
            _ => None,
        });
        assert_eq!(
            headings.collect::<Vec<_>>(),
            [(1, 2, None), (4, 3, Some(1)), (6, 1, None), (8, 2, Some(6))]
        );
        assert_eq!(events[2].kind, EventKind::TaskWord { index: 0 });
    }
}

/// The visitor has acted on the events before a refusal by the time it comes, and
/// `parse` returns none of them.
#[test]
fn a_late_refusal_follows_the_events_before_it() {
    let narrow = Limits {
        source_bytes: 24,
        occurrences: 3,
        heading_level: 2,
        ..LIMITS
    };
    let deep = OrgError::HeadingTooDeep {
        level: 3,
        limit: 2,
        offset: 6,
    };
    let many = OrgError::TooManyOccurrences {
        limit: 3,
        offset: 6,
    };
    let long = OrgError::SourceTooLong {
        length: 25,
        limit: 24,
        offset: 24,
    };
    let mut reader = Reader::new(&WORDS, narrow).expect("the words fit");
    for (source, before, error) in [
        (
            "a\n<2024-01-01 9:00>",
            1,
            OrgError::UndecidedSpelling { offset: 14 },
        ),
        ("a\nb\nc\n", 3, OrgError::EmptyTaskWord { offset: 0 }),
        // The heading is refused before it would be the event beyond the limit.
        ("a\nb\nc\n*** d", 3, deep),
        ("a\nb\nc\n** d", 3, many),
        // The length is checked before the first event.
        ("<2024-01-01 9:00>\nabcdefg", 0, long),
    ] {
        let (events, result) = visit(&mut reader, source);
        assert_eq!(events.len(), before, "{source:?}");
        if source == "a\nb\nc\n" {
            assert_eq!(result, Ok(()));
            continue;
        }
        assert_eq!(result, Err(error), "{source:?}");
        assert_eq!(parse(source, &WORDS, narrow), Err(error), "{source:?}");
    }
}

/// `parse` names the length of the source before a bad list of task words.
#[test]
fn the_length_of_the_source_comes_before_the_task_words() {
    let limits = Limits {
        source_bytes: 1,
        task_words: 1,
        ..LIMITS
    };
    assert!(matches!(
        parse("ab", &WORDS, limits),
        Err(OrgError::SourceTooLong { .. })
    ));
    assert!(matches!(
        Reader::new(&WORDS, limits),
        Err(OrgError::TooManyTaskWords { count: 3, .. })
    ));
}

#[test]
fn the_storage_follows_the_open_headings_and_not_the_events() {
    let mut reader = Reader::new(&WORDS, LIMITS).expect("the words fit");
    let words = reader.capacity_bytes();
    assert_eq!(visit(&mut reader, &"* a\nb\n".repeat(10)).1, Ok(()));
    let flat = reader.capacity_bytes();
    assert_eq!(visit(&mut reader, &"* a\nb\n".repeat(2000)).1, Ok(()));
    assert_eq!(reader.capacity_bytes(), flat);
    let nested: String = (1..=64).map(|level| "*".repeat(level) + " a\n").collect();
    assert_eq!(visit(&mut reader, &nested).1, Ok(()));
    assert!(reader.capacity_bytes() > flat);
    reader.release_capacity();
    assert_eq!(reader.capacity_bytes(), words);
    let (events, result) = visit(&mut reader, "* TODO a\n");
    assert_eq!(result, Ok(()));
    assert_eq!(Ok(events), parse("* TODO a\n", &WORDS, LIMITS));
}
