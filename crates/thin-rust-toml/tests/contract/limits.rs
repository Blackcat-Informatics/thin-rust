// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use crate::{READ, WRITE, accepted, error, over, read, write};
use thin_rust_toml::{Event, Kind, Limit, ReadError, ReadLimits, WriteError, WriteLimits};

const fn limit(name: Limit, value: u64) -> ReadLimits {
    let mut limits = READ;
    match name {
        Limit::InputBytes => limits.input_bytes = value,
        Limit::ScalarBytes => limits.scalar_bytes = value,
        Limit::Depth => limits.depth = value,
        Limit::Events => limits.events = value,
        Limit::RetainedBytes | Limit::OutputBytes => limits.retained_bytes = value,
    }
    limits
}

/// Each limit of the reader admits its own value and refuses the first count
/// over it.
#[test]
fn the_reader_stops_at_the_first_excess() {
    use Limit::{Depth, Events, RetainedBytes, ScalarBytes};
    // The document, the limit and its value, and the refusal: attempted value,
    // offset, line and column.
    type Refusal = Option<(u64, usize, usize, usize)>;
    let cases: &[(&str, Limit, u64, Refusal)] = &[
        ("a = \"bc\"", ScalarBytes, 4, None),
        ("a = \"bc\"", ScalarBytes, 3, Some((4, 7, 1, 8))),
        ("a = '''\nb'''", ScalarBytes, 8, None),
        ("a = '''\nb'''", ScalarBytes, 7, Some((8, 11, 2, 4))),
        ("a = 1234 # long comment", ScalarBytes, 4, None),
        ("a = 1234", ScalarBytes, 3, Some((4, 7, 1, 8))),
        ("abcd.efgh = 1", ScalarBytes, 4, None),
        ("ab.'c' = 1", ScalarBytes, 2, Some((3, 5, 1, 6))),
        ("\n[abcd]", ScalarBytes, 3, Some((4, 5, 2, 5))),
        ("a = [{b = []}]", Depth, 3, None),
        ("a = [{b = []}]", Depth, 2, Some((3, 10, 1, 11))),
        ("a = [\n{}]", Depth, 1, Some((2, 6, 2, 1))),
        ("[a.b.c]\nd.e.f = 1", Depth, 0, None),
        ("a = [[], [], {}]", Depth, 2, None),
        ("[a]\nb = 1", Events, 6, None),
        ("[a]\nb = 1", Events, 5, Some((6, 8, 2, 5))),
        ("[a]\nb = 1", Events, 4, Some((5, 4, 2, 1))),
        ("[a]\nb = 1", Events, 3, Some((4, 4, 2, 1))),
        ("[a]\nb = 1", Events, 2, Some((3, 3, 1, 4))),
        ("[a]\nb = 1", Events, 1, Some((2, 1, 1, 2))),
        ("[a]\nb = 1", Events, 0, Some((1, 0, 1, 1))),
        ("a = [ ]", Events, 4, None),
        ("a = [ ]", Events, 3, Some((4, 6, 1, 7))),
        ("a = [ ]", Events, 2, Some((3, 4, 1, 5))),
        ("a = { }", Events, 3, Some((4, 6, 1, 7))),
        ("\n # a", Events, 0, Some((1, 2, 2, 2))),
        ("", Events, 0, None),
        ("a.b = 1\na.c = 2", RetainedBytes, 51, None),
        ("a.b = 1\na.c = 2", RetainedBytes, 50, Some((51, 10, 2, 3))),
        ("a.b = 1\na.c = 2", RetainedBytes, 33, Some((34, 2, 1, 3))),
        // The first excess entry counts, not the last one of its key.
        ("a.b = 1\na.c = 2", RetainedBytes, 16, Some((17, 0, 1, 1))),
        ("[abc.d]", RetainedBytes, 35, Some((36, 5, 1, 6))),
        // The decoded name counts: two bytes for the character.
        ("\"\\u00e9\" = 1", RetainedBytes, 18, None),
        ("\"\\u00e9\" = 1", RetainedBytes, 17, Some((18, 0, 1, 1))),
        // A new element and a table that becomes defined create no entry.
        ("[[a]]\n[[a]]\n[b.c]\n[b]", RetainedBytes, 51, None),
        // The names of a closed inline table stay counted.
        ("a = {b = 1}\nc = 1", RetainedBytes, 51, None),
        (
            "a = {b = 1}\nc = 1",
            RetainedBytes,
            50,
            Some((51, 12, 2, 1)),
        ),
    ];
    for &(document, name, value, refusal) in cases {
        let (_, found) = read(document.as_bytes(), limit(name, value));
        let expected = refusal.map(|(attempted, offset, line, column)| {
            error(over(name, attempted), offset, line, column)
        });
        assert_eq!(found, expected, "{name:?} {value} in {document:?}");
    }
}

/// The input length is checked before any byte, and has no place.
#[test]
fn the_input_is_measured_first() {
    let input = b"\xff = 1";
    assert_eq!(
        read(input, limit(Limit::InputBytes, 5)).1,
        Some(error(Kind::Syntax, 0, 1, 1))
    );
    let expected = ReadError {
        kind: over(Limit::InputBytes, 5),
        offset: 4,
        place: None,
    };
    let (events, found) = read(input, limit(Limit::InputBytes, 4));
    assert_eq!((events.len(), found), (0, Some(expected)));
}

/// Where one item breaks two rules, the order of the checks decides.
#[test]
fn the_reader_checks_in_order() {
    let depth = ReadLimits {
        depth: 0,
        ..limit(Limit::Events, 2)
    };
    let events = ReadLimits {
        retained_bytes: 0,
        ..limit(Limit::Events, 1)
    };
    let cases: &[(&str, ReadLimits, Kind, usize)] = &[
        // The fault at 9 comes after the limit, at it and before it.
        (
            "a = \"bcd\\q\"",
            limit(Limit::ScalarBytes, 4),
            over(Limit::ScalarBytes, 5),
            8,
        ),
        (
            "a = \"bcd\\q\"",
            limit(Limit::ScalarBytes, 5),
            Kind::Syntax,
            9,
        ),
        (
            "a = \"bcd\\q\"",
            limit(Limit::ScalarBytes, 6),
            Kind::Syntax,
            9,
        ),
        // The character after a value is not part of its length.
        ("a = 123x", limit(Limit::ScalarBytes, 3), Kind::Syntax, 7),
        (
            "a = 123x",
            limit(Limit::ScalarBytes, 2),
            over(Limit::ScalarBytes, 3),
            6,
        ),
        (
            "a = 9223372036854775808",
            limit(Limit::ScalarBytes, 18),
            over(Limit::ScalarBytes, 19),
            22,
        ),
        (
            "a = 9223372036854775808",
            limit(Limit::ScalarBytes, 19),
            Kind::Range,
            4,
        ),
        (
            "a = 9223372036854775808",
            limit(Limit::Events, 2),
            Kind::Range,
            4,
        ),
        ("a = 1,", limit(Limit::Events, 2), Kind::Syntax, 5),
        ("a = 1\na = 2", limit(Limit::Events, 3), Kind::Conflict, 6),
        ("a = [", depth, over(Limit::Depth, 1), 4),
        ("a = 1", events, over(Limit::Events, 2), 0),
    ];
    for &(document, limits, kind, offset) in cases {
        let (_, found) = read(document.as_bytes(), limits);
        let found = found.map(|error| (error.kind, error.offset));
        assert_eq!(found, Some((kind, offset)), "in {document:?}");
    }
}

fn events(document: &str) -> Vec<Event<'_>> {
    accepted(document)
        .iter()
        .map(|located| located.event)
        .collect()
}

/// Each limit of the writer admits its own value and refuses the first event
/// over it.
#[test]
fn the_writer_stops_at_the_first_excess() {
    type Case<'a> = (&'a str, WriteLimits, Option<(Kind, u64)>);
    let cases: &[Case<'_>] = &[
        ("a = [{b = []}]", WriteLimits { depth: 3, ..WRITE }, None),
        (
            "a = [{b = []}]",
            WriteLimits { depth: 2, ..WRITE },
            Some((over(Limit::Depth, 3), 6)),
        ),
        ("[a]\nb = 1", WriteLimits { events: 6, ..WRITE }, None),
        (
            "[a]\nb = 1",
            WriteLimits { events: 5, ..WRITE },
            Some((over(Limit::Events, 6), 5)),
        ),
        (
            "a.b = 1\na.c = 2",
            WriteLimits {
                retained_bytes: 51,
                ..WRITE
            },
            None,
        ),
        (
            "a.b = 1\na.c = 2",
            WriteLimits {
                retained_bytes: 50,
                ..WRITE
            },
            Some((over(Limit::RetainedBytes, 51), 7)),
        ),
        // The first excess entry of the key counts.
        (
            "[abc.d.e]",
            WriteLimits {
                retained_bytes: 35,
                ..WRITE
            },
            Some((over(Limit::RetainedBytes, 36), 4)),
        ),
        (
            "a = 1",
            WriteLimits {
                output_bytes: 6,
                ..WRITE
            },
            None,
        ),
        (
            "a = 1",
            WriteLimits {
                output_bytes: 5,
                ..WRITE
            },
            Some((over(Limit::OutputBytes, 6), 2)),
        ),
        (
            "a = [1, 2]",
            WriteLimits {
                output_bytes: 8,
                ..WRITE
            },
            Some((over(Limit::OutputBytes, 9), 4)),
        ),
    ];
    for &(document, limits, refusal) in cases {
        let (_, result) = write(&events(document), limits);
        let expected = refusal.map_or(Ok(()), |(kind, index)| Err(WriteError { kind, index }));
        assert_eq!(result, expected, "writing {document:?} under {limits:?}");
    }
}

/// One event breaks every limit, and each one that is raised shows the next.
#[test]
fn the_writer_checks_in_order() {
    let mut limits = WriteLimits {
        depth: 0,
        events: 5,
        retained_bytes: 17,
        output_bytes: 10,
    };
    let result = |second: &str, limits| write(&events(&format!("a = 1\n{second}")), limits).1;
    let refuse = |kind| Err(WriteError { kind, index: 5 });

    // The key `a` again, then the array that would complete it.
    let mut conflict = events("a = 1\nb = []");
    conflict[4] = conflict[1];
    assert_eq!(write(&conflict, limits).1, refuse(Kind::Conflict));
    // An integer out of range, and a value that is no integer.
    let mut value = conflict;
    let scalar = |source| Event::Scalar {
        kind: thin_rust_toml::ScalarKind::Integer,
        source,
    };
    value[5] = scalar("9223372036854775808");
    assert_eq!(write(&value, limits).1, refuse(Kind::Range));
    value[5] = scalar("9223372036854775808x");
    assert_eq!(write(&value, limits).1, refuse(Kind::Syntax));

    assert_eq!(result("b = []", limits), refuse(over(Limit::Depth, 1)));
    limits.depth = 1;
    assert_eq!(result("b = []", limits), refuse(over(Limit::Events, 6)));
    limits.events = 7;
    assert_eq!(
        result("b = []", limits),
        refuse(over(Limit::RetainedBytes, 34))
    );
    limits.retained_bytes = 34;
    assert_eq!(
        result("b = []", limits),
        refuse(over(Limit::OutputBytes, 11))
    );
    limits.output_bytes = 13;
    assert_eq!(result("b = []", limits), Ok(()));
}
