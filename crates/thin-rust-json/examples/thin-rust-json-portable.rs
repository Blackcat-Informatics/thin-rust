// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Exercise formatted text, raw bytes and handwritten events on both targets.
#![forbid(unsafe_code)]

use thin_rust_json::{
    Error, Event, Formatter, FragmentReader, Json, JsonLines, Kind, Options, Reader, StreamReader,
    Writer, first_difference, format,
};

struct Reading;

impl Json for Reading {
    fn write_json(&self, out: &mut Writer<'_, '_>) -> Result<(), Error> {
        out.event(&Event::BeginObject)?;
        out.key("items")?;
        out.event(&Event::BeginArray)?;
        out.number("-0.0E+07")?;
        out.string("🐈")?;
        out.event(&Event::EndArray)?;
        out.event(&Event::EndObject)
    }
}

fn check() -> Result<(), Error> {
    let bytes = br#"{"items":[-0.0E+07,"\ud83d\udc08"]}"#;
    let options = Options::default();
    let mut events = Reader::new(bytes, options.limits)?;
    let mut scratch = String::new();
    let mut compact = String::new();
    Formatter::default()
        .compact()
        .write_with(options, &mut compact, |writer| {
            while let Some(event) = events.next_event_into(&mut scratch)? {
                writer.event(&event)?;
            }
            Ok(())
        })?;
    assert_eq!(compact, r#"{"items":[-0.0E+07,"🐈"]}"#);
    let mut stream = StreamReader::new(options.limits, 32);
    let mut sink = String::new();
    let mut writer = Writer::compact(&mut sink, options);
    for mut part in bytes.chunks(3) {
        while let Some(event) = stream.next_event(&mut part)? {
            writer.event(&event)?;
        }
    }
    assert_eq!(stream.finish()?, None);
    writer.finish()?;
    assert_eq!(sink, compact);
    let mut fragments = FragmentReader::new(options.limits, 16, 32);
    sink.clear();
    let mut writer = Writer::compact(&mut sink, options);
    for mut part in bytes.chunks(2) {
        while let Some(fragment) = fragments.next_fragment(&mut part)? {
            writer.fragment(&fragment)?;
        }
    }
    assert_eq!(fragments.finish()?, None);
    writer.finish()?;
    assert_eq!(sink, compact);
    let mut selected = [("items", None)];
    let mut reader = Reader::new(bytes, options.limits)?;
    reader.select_fields(&mut selected, &mut scratch)?;
    reader.finish()?;
    assert_eq!(selected[0].1, Some(r#"[-0.0E+07,"\ud83d\udc08"]"#));
    let mut lines = JsonLines::new(options.limits);
    for mut part in b"true\n0".chunks(2) {
        while let Some(record) = lines.next_record(&mut part)? {
            record.finish()?;
        }
    }
    assert_eq!(lines.finish()?.map(Reader::finish), Some(Ok(())));
    assert_eq!(lines.line(), 2);
    let pretty = "{\n  \"items\": [\n    -0.0E+07,\n    \"🐈\"\n  ]\n}";
    thin_rust_testkit::assert_json_snapshot!(inline @pretty, Reading, options);
    assert_eq!(format(bytes, options)?, pretty);
    assert_eq!(format(bytes, Options::exact())?.as_bytes(), bytes);
    assert_eq!(
        first_difference(pretty, r#"{"items":[-0.0E+07,"dog"]}"#, options)?.as_deref(),
        Some("/items/1")
    );
    for invalid in [r#"[{"a":[1,]}]"#, r#"["\ud83d"]"#, "[1e]"] {
        assert!(matches!(
            format(invalid, options),
            Err(Error {
                kind: Kind::Syntax,
                ..
            })
        ));
    }
    let mut bounded = options;
    bounded.limits.depth = 1;
    assert_eq!(
        format(bytes, bounded),
        Err(Error {
            kind: Kind::Depth,
            offset: 9
        })
    );
    Ok(())
}

fn main() {
    assert_eq!(check(), Ok(()));
}
