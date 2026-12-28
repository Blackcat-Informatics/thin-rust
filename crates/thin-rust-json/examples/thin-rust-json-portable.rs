// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Exercise formatted text, raw bytes and handwritten events on both targets.
#![forbid(unsafe_code)]

use thin_rust_json::{Error, Event, Json, Kind, Options, Writer, first_difference, format};

struct Reading;

impl Json for Reading {
    fn write_json(&self, out: &mut Writer<'_, '_>) -> Result<(), Error> {
        out.event(&Event::BeginObject)?;
        out.event(&Event::Key("items".into()))?;
        out.event(&Event::BeginArray)?;
        out.event(&Event::Number("-0.0E+07"))?;
        out.event(&Event::String("🐈".into()))?;
        out.event(&Event::EndArray)?;
        out.event(&Event::EndObject)
    }
}

fn check() -> Result<(), Error> {
    let bytes = br#"{"items":[-0.0E+07,"\ud83d\udc08"]}"#;
    let options = Options::default();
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
