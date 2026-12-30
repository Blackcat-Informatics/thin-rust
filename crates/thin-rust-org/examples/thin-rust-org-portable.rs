// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Read a small document and refuse an undecided spelling, natively and in WebAssembly.

#![forbid(unsafe_code)]

use thin_rust_org::{EventKind, Limits, OrgError, parse};

const LIMITS: Limits = Limits {
    source_bytes: 1024,
    occurrences: 64,
    heading_level: 8,
    task_words: 2,
    task_word_bytes: 8,
};

fn main() {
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
}
