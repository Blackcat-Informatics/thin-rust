// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! List the links of a document with the source of each, under limits that the
//! caller sets.

#![forbid(unsafe_code)]

use thin_rust_markdown::{Event, Limits, MarkdownError, Tag, parse};

const SOURCE: &str = "\
# Reading list

- [x] [The *guide*][guide]
- [ ] www.example.com/a?b&amp;c.

[Guide]: /guide 'Start &copy; here'
";

fn main() -> Result<(), MarkdownError> {
    let limits = Limits {
        length: 1024,
        depth: 8,
        definitions: 4,
        nodes: 64,
    };
    // The caller chooses the named character references.
    let reference = |name: &str| match name {
        "amp" => Some("&"),
        "copy" => Some("\u{a9}"),
        _ => None,
    };

    let document = parse(SOURCE, limits, reference)?;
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
    let refusal = parse(SOURCE, narrow, reference).err();
    assert_eq!(
        refusal,
        Some(MarkdownError::TooDeep {
            offset: 22,
            limit: 3
        })
    );
    Ok(())
}
