// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Tests of the writer through the public interface.
//!
//! The inputs were written for these tests. They share with the specification and the
//! type pages only the words and forms that those define, such as `true` and `.inf`. Each
//! expected text names the source of its answer: a production of YAML 1.2.2 in brackets, a section of that
//! specification, a type page of YAML 1.1, or the README for a choice of this crate.
#![forbid(unsafe_code)]

mod layout;
mod read_back;
mod refusals;
mod round_trip;
mod scalars;
mod values;

use thin_rust_yaml::{Error, Event, Layout, Limits, Properties, Style, Workspace, Writer};

/// Limits that no test input reaches. A test of a limit lowers the field that it needs.
const OPEN: Limits = Limits {
    output: u64::MAX,
    depth: u64::MAX,
    retained: u64::MAX,
};

const NONE: Properties<'static> = Properties {
    anchor: None,
    tag: None,
};
const DOC: Event<'static> = Event::DocumentStart { explicit: false };
const END: Event<'static> = Event::DocumentEnd { explicit: false };
const SEQ: Event<'static> = sequence(NONE, Layout::Auto);
const MAP: Event<'static> = mapping(NONE, Layout::Auto);
const FLOW_SEQ: Event<'static> = sequence(NONE, Layout::Flow);
const FLOW_MAP: Event<'static> = mapping(NONE, Layout::Flow);
const SEQ_END: Event<'static> = Event::SequenceEnd;
const MAP_END: Event<'static> = Event::MappingEnd;

const fn sequence(properties: Properties<'_>, layout: Layout) -> Event<'_> {
    Event::SequenceStart { properties, layout }
}

const fn mapping(properties: Properties<'_>, layout: Layout) -> Event<'_> {
    Event::MappingStart { properties, layout }
}

const fn anchor(name: &str) -> Properties<'_> {
    Properties {
        anchor: Some(name),
        tag: None,
    }
}

const fn tag(tag: &str) -> Properties<'_> {
    Properties {
        anchor: None,
        tag: Some(tag),
    }
}

const fn scalar<'a>(properties: Properties<'a>, value: &'a str, style: Style) -> Event<'a> {
    Event::Scalar {
        properties,
        value,
        style,
    }
}

const fn text(value: &str) -> Event<'_> {
    scalar(NONE, value, Style::Text)
}

const fn plain(value: &str) -> Event<'_> {
    scalar(NONE, value, Style::Plain)
}

/// Write a whole stream.
fn stream(events: &[Event<'_>], limits: Limits) -> Result<String, Error> {
    let mut out = String::new();
    let mut workspace = Workspace::default();
    let mut writer = Writer::new(&mut out, limits, &mut workspace);
    for event in events {
        writer.event(event)?;
    }
    writer.finish()?;
    Ok(out)
}

/// Write one document.
fn document(events: &[Event<'_>]) -> Result<String, Error> {
    stream(&[&[DOC], events, &[END]].concat(), OPEN)
}
