// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Write two documents that use every style and both layouts under small limits, then
//! show what a refusal leaves behind.
//!
//! The text must equal [`TEXT`] on each target. A host without an output stream, such as
//! freestanding WebAssembly, drops the printed copy, and the assertion still compares
//! the text there with the text of a native run.
#![forbid(unsafe_code)]

use thin_rust_yaml::{Error, Event, Kind, Layout, Limits, Properties, Style, Workspace, Writer};

const LIMITS: Limits = Limits {
    output: 512,
    depth: 3,
    retained: 32,
};
const NONE: Properties<'static> = Properties {
    anchor: None,
    tag: None,
};

const TEXT: &str = r#"depot: north
open: true
'no': "tab\there"
stops: &stops
- 'it''s late'
- |
  first line
  second line
- >-
  folded

  lines
- "\u263A"
? [1, 2]
: !place {lat: 48.1, lon: '-123.5'}
again: *stops
---
[]
"#;

const fn scalar(value: &str, style: Style) -> Event<'_> {
    Event::Scalar {
        properties: NONE,
        value,
        style,
    }
}

fn write(
    events: &[Event<'_>],
    limits: Limits,
    out: &mut String,
    workspace: &mut Workspace,
) -> Result<(), Error> {
    let mut writer = Writer::new(out, limits, workspace);
    for event in events {
        writer.event(event)?;
    }
    writer.finish()
}

fn events() -> Vec<Event<'static>> {
    let start = Event::DocumentStart { explicit: false };
    let end = Event::DocumentEnd { explicit: false };
    vec![
        start,
        Event::MappingStart {
            properties: NONE,
            layout: Layout::Block,
        },
        scalar("depot", Style::Text),
        scalar("north", Style::Text),
        scalar("open", Style::Text),
        scalar("true", Style::Plain),
        scalar("no", Style::Text),
        scalar("tab\there", Style::Text),
        scalar("stops", Style::Text),
        Event::SequenceStart {
            properties: Properties {
                anchor: Some("stops"),
                tag: None,
            },
            layout: Layout::Auto,
        },
        scalar("it's late", Style::SingleQuoted),
        scalar("first line\nsecond line\n", Style::Literal),
        scalar("folded\nlines", Style::Folded),
        scalar("\u{263A}", Style::DoubleQuoted),
        Event::SequenceEnd,
        Event::SequenceStart {
            properties: NONE,
            layout: Layout::Flow,
        },
        scalar("1", Style::Plain),
        scalar("2", Style::Plain),
        Event::SequenceEnd,
        Event::MappingStart {
            properties: Properties {
                anchor: None,
                tag: Some("!place"),
            },
            layout: Layout::Flow,
        },
        scalar("lat", Style::Text),
        scalar("48.1", Style::Plain),
        scalar("lon", Style::Text),
        scalar("-123.5", Style::Text),
        Event::MappingEnd,
        scalar("again", Style::Text),
        Event::Alias("stops"),
        Event::MappingEnd,
        end,
        start,
        Event::SequenceStart {
            properties: NONE,
            layout: Layout::Auto,
        },
        Event::SequenceEnd,
        end,
    ]
}

#[expect(
    clippy::print_stdout,
    reason = "the text is this example's result on standard output"
)]
fn main() -> Result<(), Error> {
    let events = events();
    let (mut out, mut workspace) = (String::new(), Workspace::default());
    write(&events, LIMITS, &mut out, &mut workspace)?;
    print!("{out}");
    // A printable character needs no escape between the quotes.
    assert_eq!(out, TEXT.replace("\\u263A", "\u{263A}"));

    // The string keeps what it held before a refused stream, and the workspace serves
    // the next one.
    let small = Limits { depth: 1, ..LIMITS };
    let refused = write(&events, small, &mut out, &mut workspace);
    let offset = "depot: north\nopen: true\n'no': \"tab\\there\"\nstops:".len() as u64;
    assert_eq!(
        refused,
        Err(Error {
            kind: Kind::Depth(1),
            offset,
        })
    );
    assert_eq!(out.len(), TEXT.len() - 3);
    Ok(())
}
