// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Read a document under small limits, list each event with its range and
//! decoded text, and write the events again. Then check one refusal of each kind
//! that a reader gives, the two spelling helpers and a refusal of the writer.
//!
//! The listing must equal [`LISTING`] on each target. A host without an output
//! stream, such as freestanding WebAssembly, drops the printed copy, and the
//! assertion still compares the text there with the text of a native run.
#![forbid(unsafe_code)]

use std::fmt::Write;
use thin_rust_toml::{
    Event, Kind, Limit, ReadError, ReadLimits, ReadScratch, Reader, WriteLimits, WriteScratch,
    Writer, push_key, push_string,
};

const READ: ReadLimits = ReadLimits {
    input_bytes: 256,
    scalar_bytes: 32,
    depth: 2,
    events: 64,
    retained_bytes: 256,
};
const WRITE: WriteLimits = WriteLimits {
    depth: 2,
    events: 64,
    retained_bytes: 256,
    output_bytes: 256,
};

const DOCUMENT: &str = "\
# route
[ depot . \"n\\u00B0 1\" ]
opens=07:30
stops=[ {at=0x1F,near=-1.5e3}, # first
]
";

const LISTING: &str = r##"0..7 Comment("# route")
8..31 TableHeader
10..15 KeySegment { form: Bare, source: "depot" } = "depot"
18..29 KeySegment { form: Basic, source: "\"n\\u00B0 1\"" } = "n° 1"
31..31 HeaderEnd
32..37 KeyValue
32..37 KeySegment { form: Bare, source: "opens" } = "opens"
38..43 Scalar { kind: LocalTime, source: "07:30" }
44..49 KeyValue
44..49 KeySegment { form: Bare, source: "stops" } = "stops"
50..51 ArrayStart
52..53 InlineTableStart
53..55 KeyValue
53..55 KeySegment { form: Bare, source: "at" } = "at"
56..60 Scalar { kind: Integer, source: "0x1F" }
61..65 KeyValue
61..65 KeySegment { form: Bare, source: "near" } = "near"
66..72 Scalar { kind: Float, source: "-1.5e3" }
72..73 InlineTableEnd
75..82 Comment("# first")
83..84 ArrayEnd
written:
# route
[depot."n\u00B0 1"]
opens = 07:30
stops = [{ at = 0x1F, near = -1.5e3 }, # first
]
"##;

/// The events of a document, one for each line, and what the writer makes of
/// them.
fn list(
    input: &str,
    scratch: &mut (ReadScratch, WriteScratch),
) -> Result<String, Box<dyn std::error::Error>> {
    let mut listing = String::new();
    let mut out = String::new();
    let (read, write) = core::mem::take(scratch);
    let mut reader = Reader::new_in(input.as_bytes(), READ, read);
    let mut writer = Writer::new_in(&mut out, WRITE, write);
    while let Some(located) = reader.next_event()? {
        write!(
            listing,
            "{}..{} {:?}",
            located.start, located.end, located.event
        )?;
        if let Some(text) = &located.text {
            write!(listing, " = {text:?}")?;
        }
        listing.push('\n');
        writer.event(located.event)?;
    }
    let (finished, write) = writer.finish_into();
    finished?;
    *scratch = (reader.into_scratch(), write);
    write!(listing, "written:\n{out}")?;
    Ok(listing)
}

/// The first refusal of `input`, read in `scratch`, which the reader gives back.
fn refusal_in(input: &[u8], scratch: ReadScratch) -> (Option<ReadError>, ReadScratch) {
    let mut reader = Reader::new_in(input, READ, scratch);
    let error = loop {
        match reader.next_event() {
            Ok(Some(_)) => {}
            Ok(None) => break None,
            Err(error) => break Some(error),
        }
    };
    (error, reader.into_scratch())
}

#[expect(
    clippy::print_stdout,
    reason = "the listing is the result of this example"
)]
fn main() {
    let mut scratch = Default::default();
    // The second pass reads and writes in the storage of the first one.
    for _ in 0..2 {
        let listing = list(DOCUMENT, &mut scratch).map_err(|error| error.to_string());
        assert_eq!(listing.as_deref(), Ok(LISTING));
    }
    assert!(scratch.0.capacity_bytes() > 0 && scratch.1.capacity_bytes() > 0);
    print!("{LISTING}");

    // A refusal leaves its storage in a state that reads the next document correctly.
    for (input, kind, offset) in [
        (&b"a = 2023-02-29"[..], Kind::Syntax, 13),
        (b"a = 0x8000000000000000", Kind::Range, 4),
        (b"a.b = 1\n[a]", Kind::Conflict, 9),
        (
            b"a = [[[]]]",
            Kind::Limit {
                limit: Limit::Depth,
                attempted: 3,
            },
            6,
        ),
    ] {
        let (error, read) = refusal_in(input, core::mem::take(&mut scratch.0));
        scratch.0 = read;
        let found = error.map(|error| (error.kind, error.offset));
        assert_eq!(found, Some((kind, offset)));
        let listing = list(DOCUMENT, &mut scratch).map_err(|error| error.to_string());
        assert_eq!(listing.as_deref(), Ok(LISTING));
    }
    scratch.0.release_capacity();
    scratch.1.release_capacity();
    assert_eq!(scratch.0.capacity_bytes() + scratch.1.capacity_bytes(), 0);

    let mut out = String::new();
    push_key(&mut out, "two words");
    out.push_str(" = ");
    push_string(&mut out, "a\tb");
    assert_eq!(out, "\"two words\" = \"a\\tb\"");
    assert!(matches!(
        Writer::new(&mut out, WRITE).event(Event::HeaderEnd),
        Err(error) if error.kind == Kind::Syntax && error.index == 0
    ));
}
