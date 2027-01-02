// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The shared values, in both layouts.
//!
//! The package holds neither this test nor its values.
#![forbid(unsafe_code)]

#[path = "contract/read_back.rs"]
mod read_back;
#[path = "contract/types.rs"]
mod types;

use read_back::{Seen, read};
use thin_rust_json::{Event as Json, Limits, Reader};
use thin_rust_yaml::{Event, Layout, Limits as Bounds, Properties, Style, Workspace, Writer};
use types::resolved;

const VALUES: &str = include_str!("values.jsonl");
const NONE: Properties<'static> = Properties {
    anchor: None,
    tag: None,
};
const BOUNDS: Bounds = Bounds {
    output: 1 << 16,
    depth: 16,
    retained: 0,
};

/// The mapping of JSON to events that the README states.
fn event<'a>(json: &'a Json<'_>, layout: Layout) -> Event<'a> {
    let scalar = |value, style| Event::Scalar {
        properties: NONE,
        value,
        style,
    };
    match json {
        Json::BeginObject => Event::MappingStart {
            properties: NONE,
            layout,
        },
        Json::BeginArray => Event::SequenceStart {
            properties: NONE,
            layout,
        },
        Json::EndObject => Event::MappingEnd,
        Json::EndArray => Event::SequenceEnd,
        Json::Key(text) | Json::String(text) => scalar(text, Style::Text),
        Json::Number(text) => scalar(text, Style::Plain),
        Json::Bool(true) => scalar("true", Style::Plain),
        Json::Bool(false) => scalar("false", Style::Plain),
        Json::Null => scalar("null", Style::Plain),
    }
}

/// Each line names the rule that its value exercises, and each value reads back equal.
#[test]
fn shared_values_read_back_in_both_layouts() {
    let resolved = resolved();
    let mut workspace = Workspace::default();
    let mut ids = std::collections::BTreeSet::new();
    for line in VALUES.lines() {
        let mut reader = Reader::text(line, Limits::default()).unwrap();
        let mut members = Vec::new();
        while let Some(json) = reader.next_event().unwrap() {
            members.push(json);
        }
        let [
            Json::BeginObject,
            Json::Key(id_key),
            Json::String(id),
            Json::Key(rule_key),
            Json::String(rule),
            Json::Key(value_key),
            value @ ..,
            Json::EndObject,
        ] = members.as_slice()
        else {
            panic!("{line}");
        };
        assert_eq!(
            (&**id_key, &**rule_key, &**value_key),
            ("id", "rule", "value")
        );
        assert!(!rule.is_empty() && ids.insert(id.clone()), "{line}");
        for layout in [Layout::Block, Layout::Flow] {
            let events: Vec<Event<'_>> = value.iter().map(|json| event(json, layout)).collect();
            let mut text = String::new();
            let mut writer = Writer::new(&mut text, BOUNDS, &mut workspace);
            writer
                .event(&Event::DocumentStart { explicit: false })
                .unwrap();
            for event in &events {
                writer.event(event).unwrap();
            }
            writer
                .event(&Event::DocumentEnd { explicit: false })
                .unwrap();
            writer.finish().unwrap();
            let expected = value.iter().map(|json| match json {
                Json::BeginObject => Seen::Mapping((None, None)),
                Json::BeginArray => Seen::Sequence((None, None)),
                Json::EndObject | Json::EndArray => Seen::End,
                _ => match event(json, layout) {
                    // The round trip checks the style, so only the type matters here.
                    Event::Scalar { value, style, .. } => {
                        Seen::Scalar((None, None), value.to_owned(), style == Style::Plain)
                    }
                    _ => unreachable!("the other events are above"),
                },
            });
            let seen = read(&text).into_iter().skip(1);
            assert!(
                seen.zip(expected.clone()).all(|pair| match pair {
                    // Text may be plain too, if no reader gives it a type.
                    (Seen::Scalar(_, a, plain), Seen::Scalar(_, b, typed)) => {
                        a == b
                            && if typed {
                                plain
                            } else {
                                !plain || !resolved.is_match(&a)
                            }
                    }
                    (a, b) => a == b,
                }),
                "{id} as {text}"
            );
            assert_eq!(read(&text).len(), 1 + expected.count(), "{id}");
        }
    }
    assert!(ids.len() > 100, "{} values", ids.len());
}
