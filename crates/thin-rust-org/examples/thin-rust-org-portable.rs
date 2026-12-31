// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Read a small document and refuse an undecided spelling, natively and in WebAssembly.

#![forbid(unsafe_code)]

use thin_rust_org::{EventKind, Limits, OrgError, Reader, VisitError, parse};

const LIMITS: Limits = Limits {
    source_bytes: 1024,
    occurrences: 64,
    heading_level: 8,
    task_words: 2,
    task_word_bytes: 8,
};

fn main() -> Result<(), OrgError> {
    let source = "* TODO Read\n- [ ] [[notes.org][the notes]]\n";
    let events = parse(source, &["TODO", "DONE"], LIMITS).unwrap_or_default();
    let mut paths = events.into_iter().filter_map(|event| match event.kind {
        EventKind::Link { path, .. } => source.get(path),
        _ => None,
    });
    assert_eq!(paths.next(), Some("notes.org"));
    assert_eq!(paths.next(), None);

    // The refusal names the start of the second span.
    let refused = parse("<2024-01-01 09:00-10:00-11:00>", &["TODO"], LIMITS);
    assert_eq!(refused, Err(OrgError::UndecidedSpelling { offset: 23 }));

    // One reader visits one document after the other. A limit of exactly the number of
    // events accepts the source, and one fewer refuses it after that many events.
    let words = ["TODO", "DONE"];
    let count = parse(source, &words, LIMITS)?.len();
    for occurrences in [count, count - 1] {
        let limits = Limits {
            occurrences,
            ..LIMITS
        };
        let expected = parse(source, &words, limits)
            .map(|_| ())
            .map_err(VisitError::Input);
        let mut reader = Reader::new(&words, limits)?;
        for _ in 0..2 {
            let mut seen = 0;
            let visited = reader.visit(source, |_| {
                seen += 1;
                Ok::<(), core::convert::Infallible>(())
            });
            assert_eq!((visited, seen), (expected, occurrences.min(count)));
        }
        // A visitor that stops at the second event ends the visit there.
        let mut calls = 0;
        let stopped = reader.visit(source, |_| {
            calls += 1;
            if calls == 2 { Err(calls) } else { Ok(()) }
        });
        assert_eq!((stopped, calls), (Err(VisitError::Visitor(2)), 2));
        reader.release_capacity();
    }
    Ok(())
}
