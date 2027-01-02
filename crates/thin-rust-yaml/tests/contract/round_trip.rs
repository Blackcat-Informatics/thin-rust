// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Random streams come back as the events that made them.

use crate::read_back::{Seen, read};
use crate::scalars::resolved;
use crate::{OPEN, stream};
use thin_rust_testkit::prop::{Choices, Config, Invalid, Strategy, run_test};
use thin_rust_testkit::{prop_assert, prop_assert_eq};
use thin_rust_yaml::{Event, Kind, Layout, Properties, Style};

/// Parts of values. Together they reach each rule on a first character, on a pair of
/// characters, on white space beside a line break and on a resolved form.
const PARTS: [&str; 44] = [
    "a",
    "b c",
    " ",
    "\n",
    "\t",
    ":",
    "#",
    "-",
    "?",
    ",",
    "[",
    "]",
    "{",
    "}",
    "&",
    "*",
    "!",
    "|",
    ">",
    "'",
    "\"",
    "\\",
    "%",
    "@",
    "`",
    "---",
    "...",
    "é",
    "\u{85}",
    "\u{2028}",
    "\u{FEFF}",
    "\u{7}",
    "\r",
    "😀",
    "0",
    "1",
    ".",
    "e+",
    "no",
    "null",
    "~",
    "=",
    "<<",
    "2026-01-02",
];
const ANCHORS: [&str; 3] = ["x", "y:", "é"];
const TAGS: [&str; 5] = [
    "!",
    "!t",
    "tag:yaml.org,2002:str",
    "tag:example.com,2026:x",
    "!a,b",
];

#[derive(Debug)]
struct Streams;

fn pick<T: Copy>(choices: &mut Choices, from: &[T]) -> Result<T, Invalid> {
    Ok(from[choices.weighted_index(&vec![1; from.len()])?])
}

fn properties(choices: &mut Choices) -> Result<Properties<'static>, Invalid> {
    Ok(Properties {
        anchor: if choices.draw(7)? == 7 {
            Some(pick(choices, &ANCHORS)?)
        } else {
            None
        },
        tag: if choices.draw(7)? == 7 {
            Some(pick(choices, &TAGS)?)
        } else {
            None
        },
    })
}

/// A scalar apart from its text, or an event without one.
type Step = (Event<'static>, String);

fn node(
    choices: &mut Choices,
    steps: &mut Vec<Step>,
    known: &mut Vec<&'static str>,
    depth: u64,
    flow: bool,
) -> Result<(), Invalid> {
    let plain = |event| (event, String::new());
    let shape = choices.draw(if depth < 5 { 7 } else { 4 })?;
    if shape == 4 && !known.is_empty() {
        steps.push(plain(Event::Alias(pick(choices, known)?)));
        return Ok(());
    }
    let properties = properties(choices)?;
    known.extend(properties.anchor);
    if shape <= 4 {
        let style = pick(
            choices,
            &[
                Style::Text,
                Style::Text,
                Style::Plain,
                Style::SingleQuoted,
                Style::DoubleQuoted,
                Style::Literal,
                Style::Folded,
            ],
        )?;
        let mut value = String::new();
        for _ in 0..choices.draw(6)? {
            value.push_str(pick(choices, &PARTS)?);
        }
        steps.push((
            Event::Scalar {
                properties,
                value: "",
                style,
            },
            value,
        ));
        return Ok(());
    }
    let layout = if flow {
        Layout::Auto
    } else {
        pick(choices, &[Layout::Auto, Layout::Block, Layout::Flow])?
    };
    let flow = flow || layout == Layout::Flow;
    let is_mapping = shape == 7;
    steps.push(plain(if is_mapping {
        Event::MappingStart { properties, layout }
    } else {
        Event::SequenceStart { properties, layout }
    }));
    for _ in 0..choices.draw(3)? {
        node(choices, steps, known, depth + 1, flow)?;
        if is_mapping {
            node(choices, steps, known, depth + 1, flow)?;
        }
    }
    steps.push(plain(if is_mapping {
        Event::MappingEnd
    } else {
        Event::SequenceEnd
    }));
    Ok(())
}

impl Strategy for Streams {
    type Value = Vec<Step>;

    fn generate(&self, choices: &mut Choices) -> Result<Self::Value, Invalid> {
        let mut steps = Vec::new();
        for _ in 0..=choices.draw(2)? {
            let explicit = choices.draw(3)? == 3;
            steps.push((Event::DocumentStart { explicit }, String::new()));
            node(choices, &mut steps, &mut Vec::new(), 0, false)?;
            let explicit = choices.draw(3)? == 3;
            steps.push((Event::DocumentEnd { explicit }, String::new()));
        }
        Ok(steps)
    }
}

fn events(steps: &[Step]) -> Vec<Event<'_>> {
    steps
        .iter()
        .map(|(event, text)| match *event {
            Event::Scalar {
                properties, style, ..
            } => Event::Scalar {
                properties,
                value: text,
                style,
            },
            event => event,
        })
        .collect()
}

fn expected(events: &[Event<'_>], plain: &[bool]) -> Vec<Seen> {
    let named = |p: Properties<'_>| (p.anchor.map(str::to_owned), p.tag.map(str::to_owned));
    let mut plain = plain.iter();
    events
        .iter()
        .filter_map(|event| match *event {
            Event::DocumentStart { .. } => Some(Seen::Document),
            Event::DocumentEnd { .. } => None,
            Event::SequenceStart { properties, .. } => Some(Seen::Sequence(named(properties))),
            Event::MappingStart { properties, .. } => Some(Seen::Mapping(named(properties))),
            Event::SequenceEnd | Event::MappingEnd => Some(Seen::End),
            Event::Scalar {
                properties,
                value,
                style,
            } => {
                let chosen = *plain.next().unwrap_or(&false);
                let is_plain = style == Style::Plain || (style == Style::Text && chosen);
                Some(Seen::Scalar(named(properties), value.to_owned(), is_plain))
            }
            Event::Alias(name) => Some(Seen::Alias(name.to_owned())),
            _ => unreachable!("an event that this crate does not have"),
        })
        .collect()
}

/// A named style that cannot spell its value gives way to double quotes, which can. So
/// every stream is complete, and no other refusal is right.
fn write(steps: &mut [Step]) -> Result<String, Kind> {
    loop {
        let events = events(steps);
        let mut out = String::new();
        let mut workspace = thin_rust_yaml::Workspace::default();
        let mut writer = thin_rust_yaml::Writer::new(&mut out, OPEN, &mut workspace);
        let refused = events
            .iter()
            .enumerate()
            .find_map(|(at, event)| writer.event(event).err().map(|error| (at, error.kind)));
        drop(writer);
        match refused {
            None => return stream(&events, OPEN).map_err(|error| error.kind),
            Some((at, Kind::Style)) => match &mut steps[at].0 {
                Event::Scalar { style, .. }
                    if !matches!(style, Style::Text | Style::DoubleQuoted) =>
                {
                    *style = Style::DoubleQuoted;
                }
                _ => return Err(Kind::Style),
            },
            Some((_, kind)) => return Err(kind),
        }
    }
}

#[test]
fn written_events_read_back_equal() {
    let resolved = resolved();
    let config = Config::with_env_cases(Config::default().cases);
    run_test(
        &config,
        "yaml::written_events_read_back_equal",
        &Streams,
        |mut steps| {
            let text = match write(&mut steps) {
                Ok(text) => text,
                Err(kind) => {
                    prop_assert!(false, "refused: {kind}");
                    return Ok(());
                }
            };
            let seen = read(&text);
            let plain: Vec<bool> = seen
                .iter()
                .filter_map(|each| match each {
                    Seen::Scalar(_, _, plain) => Some(*plain),
                    _ => None,
                })
                .collect();
            let events = events(&steps);
            prop_assert_eq!(&seen, &expected(&events, &plain), "{}", text);
            for (event, plain) in events
                .iter()
                .filter(|event| matches!(event, Event::Scalar { .. }))
                .zip(plain)
            {
                if let Event::Scalar {
                    value,
                    style: Style::Text,
                    ..
                } = event
                {
                    prop_assert!(!(plain && resolved.is_match(value)), "{value:?} has a type");
                }
            }
            Ok(())
        },
    );
}
