// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! List the links of a document with the source of each, under limits that the
//! caller sets and in storage that serves one document after the other.

#![forbid(unsafe_code)]

use thin_rust_markdown::{Event, Limits, MarkdownError, Scratch, Tag, parse_in};

const SOURCE: &str = "\
# Reading list

- [x] [The *guide*][guide]
- [ ] www.example.com/a?b&amp;c.

[Guide]: /guide 'Start &copy; here'
";

/// The nodes of the source.
const NODES: usize = 64;

fn main() -> Result<(), MarkdownError> {
    let limits = Limits {
        length: 1024,
        depth: 8,
        definitions: 4,
        nodes: NODES,
    };
    // The caller chooses the named character references.
    let reference = |name: &str| match name {
        "amp" => Some("&"),
        "copy" => Some("\u{a9}"),
        _ => None,
    };

    let mut scratch = Scratch::new();
    // The smallest node limit that reads the source. One fewer is refused, and the
    // storage then serves the next document.
    let needed = (1..=NODES)
        .find(|&nodes| {
            let few = Limits { nodes, ..limits };
            parse_in(SOURCE, few, reference, &mut scratch).is_ok()
        })
        .unwrap_or(NODES);
    let few = Limits {
        nodes: needed - 1,
        ..limits
    };
    let refusal = parse_in(SOURCE, few, reference, &mut scratch).err();
    assert!(matches!(refusal, Some(MarkdownError::TooManyNodes { .. })));
    let document = parse_in(SOURCE, limits, reference, &mut scratch)?;
    // A link of this document does not find the definition of the one before.
    let other = parse_in("[guide]", limits, reference, &mut scratch)?;
    assert_eq!(other.events().count(), 3);
    let mut links = 0;
    let mut done = 0;
    for (event, range) in document.events() {
        match event {
            Event::Start(Tag::Link {
                destination, title, ..
            }) => {
                let (expected, name, written) = [
                    ("/guide", Some("Start \u{a9} here"), "[The *guide*][guide]"),
                    (
                        "http://www.example.com/a?b&c",
                        None,
                        "www.example.com/a?b&amp;c",
                    ),
                ][links];
                assert_eq!((destination, title), (expected, name));
                assert_eq!(SOURCE.get(range), Some(written));
                links += 1;
            }
            Event::TaskMarker { checked } => done += usize::from(checked),
            _ => {}
        }
    }
    assert_eq!((links, done), (2, 1));

    let narrow = Limits { depth: 3, ..limits };
    let refusal = parse_in(SOURCE, narrow, reference, &mut scratch).err();
    assert_eq!(
        refusal,
        Some(MarkdownError::TooDeep {
            offset: 22,
            limit: 3
        })
    );
    scratch.release_capacity();
    assert_eq!(scratch.capacity_bytes(), 0);
    Ok(())
}
