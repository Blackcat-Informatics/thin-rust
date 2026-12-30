// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Compile bounded, acyclic CDDL schemas and validate borrowed CBOR events.
#![forbid(unsafe_code)]
#![no_std]
extern crate alloc;
use alloc::vec::Vec;
use thin_rust_cbor_core::{Error, Event, Kind, Options, Reader, Storage};
mod parse;

/// Compile-time resource ceilings. A schema path has at most 32 nodes.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// Maximum source bytes.
    pub bytes: usize,
    /// Total expressions, fields and named rules.
    pub nodes: usize,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            bytes: 65536,
            nodes: 2048,
        }
    }
}

/// Reason a schema cannot be compiled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    /// Unsupported or malformed grammar.
    Syntax,
    /// Repeated name or label, or overlapping alternatives.
    Ambiguous,
    /// Unknown or forward rule reference.
    Unknown,
    /// A resource bound was exceeded.
    Limit,
    /// The allocator refused storage.
    Allocation,
}
/// Schema refusal with a byte position in the source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompileError {
    /// Source byte position.
    pub offset: usize,
    /// Cause of failure.
    pub cause: Cause,
}
impl core::fmt::Display for CompileError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "CDDL at byte {}: {:?}", self.offset, self.cause)
    }
}
impl core::error::Error for CompileError {}

/// Required or optional occurrence, or a repeated array tail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Occurrence {
    /// Exactly once.
    One,
    /// At most once.
    Optional,
    /// Zero or more.
    Many,
    /// One or more.
    Some,
}

/// Literal map key. Array positions have no label.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Label<'a> {
    /// Unsigned integer label.
    Number(u64),
    /// Definite text label.
    Text(&'a str),
}
/// One array position or map entry.
#[derive(Debug)]
pub struct Field<'a> {
    /// Map label, absent for an array.
    pub label: Option<Label<'a>>,
    /// Value type in this schema.
    pub value: Id,
    /// Allowed number of occurrences.
    pub occurrence: Occurrence,
}
/// Index local to one compiled schema.
#[derive(Debug, Clone, Copy)]
pub struct Id(usize);

/// Compiled expression. String sizes count bytes.
#[derive(Debug)]
pub enum Type<'a> {
    /// Inclusive integer bounds.
    Integer(i128, i128),
    /// Byte string, optionally of exact length.
    Bytes(Option<usize>),
    /// Text string, optionally of exact encoded length.
    Text(Option<usize>),
    /// Literal text.
    Literal(&'a str),
    /// Boolean or one boolean literal.
    Bool(Option<bool>),
    /// Null value.
    Null,
    /// Any floating-point width.
    Float,
    /// Definite array with ordered positions.
    Array(Vec<Field<'a>>),
    /// Definite map in arbitrary key order.
    Map(Vec<Field<'a>>),
    /// Tagged item.
    Tag(u64, Id),
    /// Two disjoint event classes.
    Choice(Id, Id),
}
#[derive(Debug)]
struct Node<'a> {
    value: Type<'a>,
    mask: u16,
    height: usize,
}

/// A reusable schema. Rule names and literals borrow the source.
#[derive(Debug)]
pub struct Schema<'a> {
    rules: Vec<(&'a str, Id)>,
    nodes: Vec<Node<'a>>,
}

impl<'a> Schema<'a> {
    /// Look up a named rule.
    #[must_use]
    pub fn rule(&self, name: &str) -> Option<Id> {
        self.rules
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, id)| *id)
    }
    /// Inspect an expression by index. Use only indices from this schema.
    #[must_use]
    pub fn get(&self, id: Id) -> Option<&Type<'a>> {
        self.nodes.get(id.0).map(|node| &node.value)
    }

    /// Validate exactly one input against a named rule with storage S.
    ///
    /// # Errors
    /// Return a wire refusal or a type mismatch at the unexpected event.
    /// An unknown rule gives a type mismatch at zero.
    pub fn validate<S: Storage>(
        &self,
        name: &str,
        input: &[u8],
        options: Options,
    ) -> Result<(), Error> {
        let id = self.rule(name).ok_or_else(|| mismatch(0))?;
        let mut reader = Reader::<S>::new(input, options)?;
        self.consume(id, &mut reader)?;
        reader.finish()
    }

    fn consume<S: Storage>(&self, id: Id, r: &mut Reader<'_, S>) -> Result<(), Error> {
        let offset = r.position();
        let event = r.next_event()?.ok_or_else(|| mismatch(offset))?;
        self.accept(id, event, r, offset)
    }

    fn accept<S: Storage>(
        &self,
        mut id: Id,
        event: Event<'_>,
        r: &mut Reader<'_, S>,
        at: usize,
    ) -> Result<(), Error> {
        while let Type::Choice(a, b) = self.nodes[id.0].value {
            id = if self.nodes[a.0].mask & class(event) != 0 {
                a
            } else {
                b
            };
        }
        let valid = match (&self.nodes[id.0].value, event) {
            (Type::Integer(lo, hi), Event::Unsigned(n)) => (*lo..=*hi).contains(&i128::from(n)),
            (Type::Integer(lo, hi), Event::Negative(n)) => (*lo..=*hi).contains(&!i128::from(n)),
            (Type::Bytes(n), Event::Bytes(b)) => n.is_none_or(|n| b.len() == n),
            (Type::Text(n), Event::Text(s)) => n.is_none_or(|n| s.len() == n),
            (Type::Literal(x), Event::Text(s)) => *x == s,
            (Type::Bool(x), Event::Bool(b)) => x.is_none_or(|x| x == b),
            (Type::Float, Event::Float(_)) | (Type::Null, Event::Null) => true,
            (Type::Tag(n, child), Event::Tag(tag)) if tag == *n => return self.consume(*child, r),
            (Type::Map(fields), Event::BeginMap(Some(n))) => {
                let mut seen = 0u64;
                if n > fields.len() as u64 {
                    return Err(mismatch(at));
                }
                for _ in 0..n {
                    let key = r.position();
                    let label = match r.next_event()? {
                        Some(Event::Text(text)) => Label::Text(text),
                        Some(Event::Unsigned(n)) => Label::Number(n),
                        _ => return Err(mismatch(key)),
                    };
                    let i = fields
                        .iter()
                        .position(|field| field.label == Some(label))
                        .ok_or_else(|| mismatch(key))?;
                    if seen & (1 << i) != 0 {
                        return Err(mismatch(key));
                    }
                    seen |= 1 << i;
                    self.consume(fields[i].value, r)?;
                }
                if fields
                    .iter()
                    .enumerate()
                    .any(|(i, f)| f.occurrence == Occurrence::One && seen & (1 << i) == 0)
                {
                    return Err(mismatch(r.position()));
                }
                r.next_event()? == Some(Event::End)
            }
            (Type::Array(fields), Event::BeginArray(Some(mut n))) => {
                for field in fields {
                    let count = match field.occurrence {
                        Occurrence::One => 1,
                        Occurrence::Optional => n.min(1),
                        Occurrence::Many => n,
                        Occurrence::Some => n.max(1),
                    };
                    if count > n {
                        return Err(mismatch(r.position()));
                    }
                    for _ in 0..count {
                        self.consume(field.value, r)?;
                    }
                    n -= count;
                }
                n == 0 && r.next_event()? == Some(Event::End)
            }
            _ => false,
        };
        if valid { Ok(()) } else { Err(mismatch(at)) }
    }
}
fn mismatch(offset: usize) -> Error {
    Error {
        kind: Kind::Type,
        offset,
    }
}
fn class(event: Event<'_>) -> u16 {
    match event {
        Event::Unsigned(_) => 1,
        Event::Negative(_) => 2,
        Event::Bytes(_) => 4,
        Event::Text(_) => 8,
        Event::Bool(_) => 16,
        Event::Null => 32,
        Event::Float(_) => 64,
        Event::BeginArray(_) => 128,
        Event::BeginMap(_) => 256,
        Event::Tag(_) => 512,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::{Cause, Limits, Options, Schema};
    use thin_rust_cbor_core::Fixed;
    #[test]
    fn token_boundaries_and_budget_are_checked_during_compilation() {
        for source in [
            "a = uint.size2",
            "a = - 1",
            "a- = 1",
            "a = {0:bool,0:tstr}",
            "a = [? uint, tstr]",
            "a = a",
        ] {
            assert!(
                Schema::compile(source, Limits::default()).is_err(),
                "{source}"
            );
        }
        assert_eq!(
            Schema::compile("n = uint", Limits { bytes: 8, nodes: 1 })
                .expect_err("node and rule")
                .cause,
            Cause::Limit
        );
    }
    #[test]
    fn tags_sizes_and_disjoint_choices_consume_one_complete_item() {
        let source = concat!("label = tstr .size 2 value = null / #", "6.42(label)");
        let schema = Schema::compile(source, Limits::default()).expect("schema");
        let check = |bytes: &[u8]| schema.validate::<Fixed>("value", bytes, Options::default());
        assert!(check(&[0xf6]).is_ok());
        assert!(check(&[0xd8, 42, 0x62, 0xc3, 0xa9]).is_ok());
        assert!(check(&[0xd8, 42, 0x61, b'x']).is_err());
        assert!(check(&[0xf6, 0]).is_err());
    }
}
