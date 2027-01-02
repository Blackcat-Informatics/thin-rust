// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Refusals, limits and the order of events.

use crate::{
    DOC, END, FLOW_SEQ, MAP, MAP_END, NONE, OPEN, SEQ, SEQ_END, anchor, mapping, scalar, stream,
    tag, text,
};
use thin_rust_error::ErrorValue;
use thin_rust_testkit::error_capture::{Capture, Event as Field};
use thin_rust_yaml::{Error, Event, Kind, Layout, Limits, Style, Workspace, Writer};

/// Write the events after `kept`. Check what holds for every refusal: the string has its
/// old content, and the error stays.
fn refusal(events: &[Event<'_>], limits: Limits) -> Option<Error> {
    let mut out = String::from("kept");
    let mut workspace = Workspace::default();
    let mut writer = Writer::new(&mut out, limits, &mut workspace);
    let refused = events.iter().find_map(|event| writer.event(event).err());
    if let Some(error) = refused {
        assert_eq!(writer.event(&DOC), Err(error));
        assert_eq!(writer.drain(|_| Err(())), Ok(()), "bytes after a refusal");
        assert_eq!(writer.finish(), Err(error));
        assert_eq!(out, "kept");
    }
    refused
}

/// The README states the refusals of a style, a layout and an alias. The others come from
/// the productions beside them: [34] leaves the byte order mark out of `ns-char`, and 6.9.1
/// asks for a local tag or a valid URI.
#[test]
fn each_refusal_has_its_kind_and_offset() {
    let long = Event::Alias("x");
    let cases: &[(Kind, u64, &[Event<'_>])] = &[
        (
            Kind::Style,
            5,
            &[
                MAP,
                text("k"),
                text("v"),
                scalar(NONE, "\r", Style::Literal),
            ],
        ),
        (Kind::Layout, 1, &[FLOW_SEQ, mapping(NONE, Layout::Block)]),
        // [98] at least one character.
        (Kind::Tag, 0, &[scalar(tag(""), "a", Style::Text)]),
        // [39] no space.
        (Kind::Tag, 0, &[scalar(tag("a b:c"), "a", Style::Text)]),
        // 6.9.1 neither local nor a URI.
        (Kind::Tag, 0, &[scalar(tag("no-scheme"), "a", Style::Text)]),
        // [39] two digits after `%`, and ASCII alone.
        (Kind::Tag, 0, &[scalar(tag("!a%2"), "a", Style::Text)]),
        (Kind::Tag, 0, &[scalar(tag("!é"), "a", Style::Text)]),
        // [103] at least one character.
        (Kind::Anchor, 0, &[scalar(anchor(""), "a", Style::Text)]),
        // [102] no white space, no flow indicator and no byte order mark.
        (Kind::Anchor, 0, &[scalar(anchor("a b"), "a", Style::Text)]),
        (Kind::Anchor, 0, &[scalar(anchor("a]"), "a", Style::Text)]),
        (
            Kind::Anchor,
            0,
            &[scalar(anchor("a\u{FEFF}"), "a", Style::Text)],
        ),
        (Kind::Alias, 4, &[SEQ, text("a"), long]),
        // 3.2.2.2 an anchor ends with its document.
        (
            Kind::Alias,
            9,
            &[scalar(anchor("x"), "a", Style::Text), END, DOC, long],
        ),
    ];
    for &(kind, offset, events) in cases {
        let events = [&[DOC], events].concat();
        assert_eq!(
            refusal(&events, OPEN),
            Some(Error { kind, offset }),
            "{events:?}"
        );
    }
}

/// Each limit accepts its own value and refuses the next step.
#[test]
fn each_limit_refuses_the_first_step_beyond_it() {
    let named = |name| scalar(anchor(name), "v", Style::Text);
    let events = [
        DOC,
        SEQ,
        SEQ,
        named("ab"),
        named("ab"),
        named("c"),
        SEQ_END,
        SEQ_END,
        END,
    ];
    let text = stream(&events, OPEN).unwrap();
    assert_eq!(text, "- - &ab v\n  - &ab v\n  - &c v\n");
    let exact = Limits {
        output: text.len() as u64,
        depth: 2,
        // Two distinct names of three bytes, and 16 for each.
        retained: 3 + 2 * 16,
    };
    assert_eq!(stream(&events, exact), Ok(text));
    for (limits, kind, offset) in [
        (Limits { depth: 1, ..exact }, Kind::Depth(1), 0),
        (Limits { depth: 0, ..exact }, Kind::Depth(0), 0),
        (
            Limits {
                retained: 34,
                ..exact
            },
            Kind::Retained(34),
            20,
        ),
        (
            Limits {
                retained: 17,
                ..exact
            },
            Kind::Retained(17),
            1,
        ),
    ] {
        assert_eq!(refusal(&events, limits), Some(Error { kind, offset }));
    }
    // The output limit holds at every byte, and the offset is that of the last event
    // that fits.
    let ends = [0, 0, 1, 10, 20, 29, 29, 29, 29];
    for output in 0..exact.output {
        let offset = ends.into_iter().rfind(|&end| end <= output).unwrap();
        let kind = Kind::Output(output);
        assert_eq!(
            refusal(&events, Limits { output, ..exact }),
            Some(Error { kind, offset })
        );
    }
}

/// The grammar of events, as [`Event`] states it, accepts or refuses each event in each
/// kind of place. A stream that stops inside a document is incomplete.
#[test]
fn the_order_of_events_is_checked() {
    // The place, its events, and whether it takes a start of a document, the end of one,
    // a node, the end of a sequence and the end of a mapping.
    let places: [(&str, &[Event<'_>], [bool; 5]); 9] = [
        ("between documents", &[], [true, false, false, false, false]),
        ("before a root", &[DOC], [false, false, true, false, false]),
        (
            "after a root",
            &[DOC, text("a")],
            [false, true, false, false, false],
        ),
        (
            "in a sequence",
            &[DOC, SEQ],
            [false, false, true, true, false],
        ),
        (
            "in a flow sequence",
            &[DOC, FLOW_SEQ, text("a")],
            [false, false, true, true, false],
        ),
        (
            "before a key",
            &[DOC, MAP],
            [false, false, true, false, true],
        ),
        (
            "before a value",
            &[DOC, MAP, text("a")],
            [false, false, true, false, false],
        ),
        (
            "after a value",
            &[DOC, MAP, text("a"), text("b")],
            [false, false, true, false, true],
        ),
        (
            "after a collection",
            &[DOC, SEQ, SEQ_END],
            [false, true, false, false, false],
        ),
    ];
    let steps: [&[Event<'_>]; 5] = [
        &[DOC],
        &[END],
        &[text("a"), SEQ, MAP, Event::Alias("x")],
        &[SEQ_END],
        &[MAP_END],
    ];
    for (place, before, accepted) in places {
        for (events, accepted) in steps.iter().zip(accepted) {
            for &event in *events {
                let result = refusal(&[before, &[event]].concat(), OPEN).map(|error| error.kind);
                let expected = match event {
                    _ if !accepted => Some(Kind::Order),
                    Event::Alias(_) => Some(Kind::Alias),
                    _ => None,
                };
                assert_eq!(result, expected, "{event:?} {place}");
            }
        }
        let end = stream(before, OPEN).map_err(|error| error.kind);
        let complete = before.is_empty();
        assert_eq!(
            end.err(),
            (!complete).then_some(Kind::Incomplete),
            "{place}"
        );
    }
}

/// A caller reads the code, the limit and the offset without parsing a message.
#[test]
fn an_error_gives_its_code_and_fields() {
    for (kind, expected) in [
        (Kind::Order, "yaml-order offset=7B"),
        (Kind::Incomplete, "yaml-incomplete offset=7B"),
        (Kind::Style, "yaml-style offset=7B"),
        (Kind::Layout, "yaml-layout offset=7B"),
        (Kind::Tag, "yaml-tag offset=7B"),
        (Kind::Anchor, "yaml-anchor offset=7B"),
        (Kind::Alias, "yaml-alias offset=7B"),
        (Kind::Output(3), "yaml-output limit=3B offset=7B"),
        (Kind::Depth(3), "yaml-depth limit=3 offset=7B"),
        (Kind::Retained(3), "yaml-retained limit=3B offset=7B"),
        (Kind::Allocation, "yaml-allocation offset=7B"),
    ] {
        let error = Error { kind, offset: 7 };
        let capture = Capture::read(&error);
        let mut line = vec![capture.code.to_owned()];
        for event in &capture.events {
            line.push(match event {
                Field::Value(Some(name), ErrorValue::ByteCount(count)) => {
                    format!("{name}={count}B")
                }
                Field::Value(Some(name), ErrorValue::Unsigned(count)) => format!("{name}={count}"),
                _ => panic!("a field of another type"),
            });
        }
        assert_eq!(line.join(" "), expected);
    }
}

#[test]
fn a_dropped_writer_leaves_no_text() {
    let mut out = String::from("kept");
    let mut workspace = Workspace::default();
    let mut writer = Writer::new(&mut out, OPEN, &mut workspace);
    writer.event(&DOC).unwrap();
    writer.event(&text("a")).unwrap();
    drop(writer);
    assert_eq!(out, "kept");
}
