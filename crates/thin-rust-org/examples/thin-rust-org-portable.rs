// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! List the open tasks of a document with their links, under limits that the
//! caller sets.

#![forbid(unsafe_code)]

use thin_rust_org::{EventKind, Limits, OrgError, parse};

const SOURCE: &str = "\
* TODO [#A] Read [[https://orgmode.org][the manual]] :doc:
:PROPERTIES:
:ID: a1
:END:
** DONE Make notes
";

fn main() -> Result<(), OrgError> {
    let limits = Limits {
        length: 1024,
        occurrences: 64,
        level: 4,
        task_words: 2,
        task_word_length: 8,
    };
    let events = parse(SOURCE, &["TODO", "DONE"], limits)?;

    let mut tasks = 0;
    let mut links = 0;
    for event in &events {
        match &event.kind {
            EventKind::TaskWord { word } => {
                tasks += usize::from(SOURCE.get(word.clone()) == Some("TODO"));
            }
            EventKind::Link { path, .. } => {
                assert_eq!(SOURCE.get(path.clone()), Some("https://orgmode.org"));
                links += 1;
            }
            _ => {}
        }
    }
    assert_eq!((tasks, links), (1, 1));
    let replayed: String = events
        .iter()
        .filter_map(|event| SOURCE.get(event.range.clone()))
        .collect();
    assert_eq!(replayed, SOURCE);

    let narrow = Limits { level: 1, ..limits };
    let refusal = parse(SOURCE, &["TODO"], narrow).err();
    assert_eq!(
        refusal,
        Some(OrgError::HeadingTooDeep {
            offset: 86,
            limit: 1
        })
    );
    Ok(())
}
