// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Map located events into a value tree that keeps each token's byte span, as an
//! adapter for a caller that refers to its input by offset. Show the refusals
//! at the caller's limits with their kinds and offsets.
#![forbid(unsafe_code)]

use std::ops::Range;

use thin_rust_json::{Error, Event, Kind, Limits, Located, Reader};

/// A value with the bytes of its first token and of its last one.
#[derive(Debug, PartialEq)]
enum Node {
    Number {
        lexeme: String,
        span: Range<usize>,
    },
    Text {
        value: String,
        span: Range<usize>,
    },
    Object {
        members: Vec<(Member, Node)>,
        span: Range<usize>,
    },
    Array {
        items: Vec<Node>,
        span: Range<usize>,
    },
    Literal {
        span: Range<usize>,
    },
}

/// A member name and its span.
#[derive(Debug, PartialEq)]
struct Member {
    name: String,
    span: Range<usize>,
}

fn take<'a>(reader: &mut Reader<'a>) -> Result<Located<'a>, Error> {
    reader.next_located()?.ok_or(Error {
        kind: Kind::Syntax,
        offset: 0,
    })
}

fn node<'a>(reader: &mut Reader<'a>, first: Located<'a>) -> Result<Node, Error> {
    let span = first.start..first.end;
    Ok(match first.event {
        Event::Number(lexeme) => Node::Number {
            lexeme: lexeme.to_owned(),
            span,
        },
        Event::String(text) => Node::Text {
            value: text.into_owned(),
            span,
        },
        Event::Bool(_) | Event::Null => Node::Literal { span },
        Event::BeginArray => {
            let mut items = Vec::new();
            loop {
                let next = take(reader)?;
                if matches!(next.event, Event::EndArray) {
                    return Ok(Node::Array {
                        items,
                        span: span.start..next.end,
                    });
                }
                items.push(node(reader, next)?);
            }
        }
        Event::BeginObject => {
            let mut members = Vec::new();
            loop {
                let next = take(reader)?;
                let Event::Key(name) = next.event else {
                    return Ok(Node::Object {
                        members,
                        span: span.start..next.end,
                    });
                };
                let member = Member {
                    name: name.into_owned(),
                    span: next.start..next.end,
                };
                let value = take(reader)?;
                members.push((member, node(reader, value)?));
            }
        }
        Event::Key(_) | Event::EndArray | Event::EndObject => {
            return Err(Error {
                kind: Kind::Syntax,
                offset: first.start,
            });
        }
    })
}

fn map(source: &str, limits: Limits) -> Result<Node, Error> {
    let mut reader = Reader::text(source, limits)?;
    let first = take(&mut reader)?;
    let value = node(&mut reader, first)?;
    reader.finish()?;
    Ok(value)
}

fn main() -> Result<(), Error> {
    let limits = Limits::default();
    let source = "{\"a\": -0.10E+2, \"a\": [true, \"x\"]}";
    let value = map(source, limits)?;
    let Node::Object { members, .. } = &value else {
        return Err(Error {
            kind: Kind::Syntax,
            offset: 0,
        });
    };
    assert_eq!(members.len(), 2, "duplicate members keep their order");
    let Node::Number { lexeme, span } = &members[0].1 else {
        return Err(Error {
            kind: Kind::Syntax,
            offset: 0,
        });
    };
    assert_eq!(lexeme, "-0.10E+2");
    assert_eq!(source.get(span.clone()), Some("-0.10E+2"));
    assert_eq!(members[1].0.name, "a");
    assert_eq!(source.get(members[1].0.span.clone()), Some("\"a\""));

    let shallow = Limits { depth: 1, ..limits };
    let refused = map("[[1]]", shallow).err();
    assert_eq!(refused.map(|e| (e.kind, e.offset)), Some((Kind::Depth, 1)));
    let short = Limits { input: 4, ..limits };
    let refused = map("[1, 2]", short).err();
    assert_eq!(refused.map(|e| (e.kind, e.offset)), Some((Kind::Input, 4)));
    Ok(())
}
