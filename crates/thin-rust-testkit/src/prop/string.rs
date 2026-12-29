// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Strings that match a regular expression. The feature `regex` provides this
//! module and is off by default, so a caller without it builds no engine.
//!
//! The generator walks the syntax tree that `thin-rust-regex` resolves, and
//! each string it makes matches the entire pattern:
//!
//! * a literal is written as is;
//! * a character class draws one of its characters, each equally likely, and
//!   shrinks to the lowest;
//! * an alternation draws a branch, each equally likely, and shrinks to the
//!   first;
//! * a repetition draws a count between its bounds, each equally likely, and
//!   shrinks to the minimum. One without an upper bound (`*`, `+`, `{n,}`) stops
//!   at 32 repetitions beyond its minimum, or at 32 in all when the minimum is
//!   0 or 1;
//! * an anchor (`^`, `$`, `\A`, `\z`) writes nothing. It is admitted only where
//!   nothing can stand between it and its edge of the string.
//!
//! A word boundary (`\b`, `\B` and their variants), an anchor in any other
//! place and a class without characters are refused when the pattern is parsed.

use std::fmt;
use std::sync::Arc;

use thin_rust_regex::Parser;
use thin_rust_regex::tree::{Class, Condition, Form, Term};

use super::choices::{Choices, Invalid};
use super::collection::{SizeRange, Sizer};
use super::strategy::Strategy;

/// The extra repetitions of a loop without an upper bound.
const UNBOUNDED_EXTRA: u32 = 32;

/// A pattern that does not parse, or one that this generator cannot honor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegexError {
    pattern: String,
    message: String,
}

impl fmt::Display for RegexError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "cannot generate strings for /{}/: {}",
            self.pattern, self.message
        )
    }
}

impl std::error::Error for RegexError {}

#[derive(Debug)]
enum Node {
    Empty,
    Literal(String),
    /// The characters and their count, which is at least one.
    Class(Class, u64),
    Repeat(Box<Self>, SizeRange),
    Concat(Vec<Self>),
    Alternation(Vec<Self>),
}

/// Strings that match one pattern. See the module documentation.
#[derive(Clone)]
pub struct RegexStrategy {
    pattern: Arc<str>,
    root: Arc<Node>,
}

impl fmt::Debug for RegexStrategy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("RegexStrategy").field(&self.pattern).finish()
    }
}

impl RegexStrategy {
    /// The pattern that the strings match.
    #[must_use]
    pub fn pattern(&self) -> &str {
        &self.pattern
    }
}

/// Strings that match all of `pattern`.
///
/// # Errors
///
/// When the pattern does not parse, or holds a part that the
/// the parts that the module documentation names as refused.
pub fn string_regex(pattern: &str) -> Result<RegexStrategy, RegexError> {
    let error = |message: String| RegexError {
        pattern: pattern.to_owned(),
        message,
    };
    let term = Parser::default()
        .parse(pattern)
        .map_err(|refused| error(refused.to_string()))?;
    let whole = Edges {
        start: true,
        end: true,
    };
    let root = compile(term, whole).map_err(error)?;
    Ok(RegexStrategy {
        pattern: pattern.into(),
        root: Arc::new(root),
    })
}

/// Strings that match all of `pattern`, for a pattern fixed in a test.
///
/// # Panics
///
/// When [`string_regex`] refuses the pattern, with its reason.
#[must_use]
pub fn regex(pattern: &str) -> RegexStrategy {
    string_regex(pattern).unwrap_or_else(|error| panic!("{error}"))
}

/// Which edges of the string a node is sure to touch.
#[derive(Clone, Copy)]
struct Edges {
    start: bool,
    end: bool,
}

fn compile(term: Term, at: Edges) -> Result<Node, String> {
    Ok(match term.into_form() {
        Form::Empty => Node::Empty,
        Form::Text(text) => Node::Literal(text),
        Form::Scalar(class) => class_node(class)?,
        Form::Assert(condition) => anchor(condition, at)?,
        Form::Group(group) => compile(*group.body, at)?,
        Form::Repeat(repeat) => {
            // A second round starts where the first one stopped.
            let once = repeat.most == Some(1);
            let at = Edges {
                start: at.start && once,
                end: at.end && once,
            };
            let most = repeat.most.unwrap_or_else(|| match repeat.fewest {
                0 | 1 => UNBOUNDED_EXTRA,
                fewest => fewest.saturating_add(UNBOUNDED_EXTRA),
            });
            let size = SizeRange::new(repeat.fewest as usize, most as usize);
            Node::Repeat(Box::new(compile(*repeat.body, at)?), size)
        }
        Form::Sequence(parts) => {
            let writes = |part: &Term| part.most_bytes() != Some(0);
            let first = parts.iter().position(writes).unwrap_or(parts.len());
            let last = parts.iter().rposition(writes).unwrap_or(0);
            let nodes = parts.into_iter().enumerate().map(|(index, part)| {
                let at = Edges {
                    start: at.start && index <= first,
                    end: at.end && index >= last,
                };
                compile(part, at)
            });
            Node::Concat(nodes.collect::<Result<_, _>>()?)
        }
        Form::Branches(branches) => {
            let nodes = branches.into_iter().map(|branch| compile(branch, at));
            Node::Alternation(nodes.collect::<Result<_, _>>()?)
        }
    })
}

/// An anchor holds at its own edge of the string and writes nothing there.
fn anchor(condition: Condition, at: Edges) -> Result<Node, String> {
    let (edge, holds) = match condition {
        Condition::InputStart | Condition::LfLineStart | Condition::AnyLineStart => {
            ("start", at.start)
        }
        Condition::InputEnd | Condition::LfLineEnd | Condition::AnyLineEnd => ("end", at.end),
        other => return Err(format!("the assertion {other:?} cannot be generated")),
    };
    if holds {
        Ok(Node::Empty)
    } else {
        Err(format!(
            "the assertion {condition:?} cannot be generated away from the {edge} of the string"
        ))
    }
}

fn class_node(class: Class) -> Result<Node, String> {
    let total = class
        .ranges()
        .iter()
        .map(|&(start, end)| u64::from(end - start) + 1)
        .sum();
    if total == 0 {
        return Err("a character class matches nothing".to_owned());
    }
    Ok(Node::Class(class, total))
}

fn generate(node: &Node, choices: &mut Choices, out: &mut String) -> Result<(), Invalid> {
    match node {
        Node::Empty => {}
        Node::Literal(text) => out.push_str(text),
        Node::Class(class, total) => out.push(nth(class, choices.draw(total - 1)?)),
        Node::Repeat(body, size) => {
            let sizer = Sizer::start(choices, *size);
            let mut count = 0;
            while sizer.more(choices, count, false)? {
                generate(body, choices, out)?;
                count += 1;
            }
        }
        Node::Concat(parts) => {
            for part in parts {
                generate(part, choices, out)?;
            }
        }
        Node::Alternation(branches) => {
            let last = branches.len() as u64 - 1;
            #[expect(
                clippy::cast_possible_truncation,
                reason = "the draw is at most the index of the last branch"
            )]
            let index = choices.draw(last)? as usize;
            generate(&branches[index], choices, out)?;
        }
    }
    Ok(())
}

/// The character at `index` in the order of the class.
fn nth(class: &Class, index: u64) -> char {
    let mut left = index;
    class
        .ranges()
        .iter()
        .find_map(|&(start, end)| {
            let size = u64::from(end - start) + 1;
            if left < size {
                return u32::try_from(left)
                    .ok()
                    .and_then(|offset| char::from_u32(start + offset));
            }
            left -= size;
            None
        })
        .expect("the class holds a character at each index below its count")
}

impl Strategy for RegexStrategy {
    type Value = String;

    fn generate(&self, choices: &mut Choices) -> Result<String, Invalid> {
        let mut out = String::new();
        generate(&self.root, choices, &mut out)?;
        Ok(out)
    }
}
