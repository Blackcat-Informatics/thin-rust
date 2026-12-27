// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The resolved syntax tree of a pattern.
//!
//! Flags, escapes and set operations are already applied in the tree. Each
//! node is a [`Term`]: a [`Form`] together with facts about everything below
//! it.

use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;

pub use crate::class::Class;

/// A zero-width condition on a position of the input.
///
/// A word character follows the Unicode definition, except in the variants
/// whose names start with `Ascii`, where it follows the ASCII definition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Condition {
    /// The start of the input.
    InputStart,
    /// The end of the input.
    InputEnd,
    /// The start of a line, where LF ends a line.
    LfLineStart,
    /// The end of a line, where LF ends a line.
    LfLineEnd,
    /// The start of a line, where CR, LF or CRLF ends a line.
    AnyLineStart,
    /// The end of a line, where CR, LF or CRLF ends a line.
    AnyLineEnd,
    /// A word boundary.
    WordEdge,
    /// A position that is not a word boundary.
    NotWordEdge,
    /// The start of a word.
    WordOpens,
    /// The end of a word.
    WordCloses,
    /// No word scalar is immediately before the position.
    NoWordBehind,
    /// No word scalar is immediately after the position.
    NoWordAhead,
    /// A word boundary, by the ASCII definition.
    AsciiWordEdge,
    /// Not a word boundary, by the ASCII definition.
    AsciiNotWordEdge,
    /// The start of a word, by the ASCII definition.
    AsciiWordOpens,
    /// The end of a word, by the ASCII definition.
    AsciiWordCloses,
    /// No ASCII word character is immediately before the position.
    AsciiNoWordBehind,
    /// No ASCII word character is immediately after the position.
    AsciiNoWordAhead,
}

impl Condition {
    /// A distinct index for each condition, counted densely from zero and
    /// below 32, so that `1 << slot` names the condition in a `u32` set.
    #[must_use]
    pub const fn slot(self) -> u32 {
        self as u32
    }

    /// The set that holds this condition alone.
    const fn mask(self) -> u32 {
        1 << self.slot()
    }
}

/// A span of the pattern whose match position is recorded.
#[derive(Debug)]
pub struct Group {
    /// The number of the group, counted from one in the order of opening
    /// parentheses. Numbers can be absent from a tree, because a part that is
    /// repeated zero times is not kept.
    pub number: u32,
    /// The name of the group, if it has one.
    pub label: Option<String>,
    /// What the group matches.
    pub body: Box<Term>,
}

/// A part matched a counted number of times.
#[derive(Debug)]
pub struct Repeat {
    /// The part that is repeated.
    pub body: Box<Term>,
    /// The least number of times.
    pub fewest: u32,
    /// The greatest number of times, not below `fewest`; `None` is unbounded.
    pub most: Option<u32>,
    /// Whether more repetitions are tried before fewer.
    pub greedy: bool,
}

/// The shape of a [`Term`].
#[derive(Debug)]
pub enum Form {
    /// The empty text.
    Empty,
    /// Exact, nonempty text.
    Text(String),
    /// One scalar from a set.
    Scalar(Class),
    /// A zero-width condition.
    Assert(Condition),
    /// A recorded group.
    Group(Group),
    /// A repetition.
    Repeat(Repeat),
    /// Parts matched one after another, in order.
    Sequence(Vec<Term>),
    /// Alternatives tried in the order of the pattern.
    Branches(Vec<Term>),
}

/// A node of the syntax tree.
///
/// The byte bounds and the set of conditions cover the node and everything
/// below it.
#[derive(Debug)]
pub struct Term {
    form: Form,
    least_bytes: usize,
    most_bytes: Option<usize>,
    conditions: u32,
}

impl Term {
    /// A term that matches exactly `text`: [`Form::Text`], or [`Form::Empty`]
    /// when `text` is empty.
    #[must_use]
    pub fn exact(text: String) -> Self {
        Self::from_form(Form::Text(text))
    }

    /// The shape of this node.
    #[must_use]
    pub fn form(&self) -> &Form {
        &self.form
    }

    /// The shape of this node, with ownership of its strings and children.
    #[must_use]
    pub fn into_form(self) -> Form {
        self.form
    }

    /// A lower bound on the bytes a match consumes. It saturates at
    /// `usize::MAX`.
    #[must_use]
    pub fn least_bytes(&self) -> usize {
        self.least_bytes
    }

    /// An upper bound on the bytes a match consumes, or `None` when there is
    /// no finite bound that fits `usize`.
    #[must_use]
    pub fn most_bytes(&self) -> Option<usize> {
        self.most_bytes
    }

    /// Whether any zero-width condition occurs in this node or below it.
    #[must_use]
    pub fn has_conditions(&self) -> bool {
        self.conditions != 0
    }

    /// Whether testing a match needs context beyond the current position:
    /// some condition other than [`Condition::InputStart`] and
    /// [`Condition::LfLineStart`] occurs.
    #[must_use]
    pub fn needs_context(&self) -> bool {
        let free = Condition::InputStart.mask() | Condition::LfLineStart.mask();
        self.conditions & !free != 0
    }

    /// Builds the node for `form`, computing its bounds and conditions. Empty
    /// text becomes [`Form::Empty`].
    pub(crate) fn from_form(form: Form) -> Self {
        let mut conditions = 0;
        let (form, least_bytes, most_bytes) = match form {
            Form::Text(text) if text.is_empty() => (Form::Empty, 0, Some(0)),
            Form::Text(text) => {
                let len = text.len();
                (Form::Text(text), len, Some(len))
            }
            Form::Empty => (Form::Empty, 0, Some(0)),
            Form::Scalar(class) => {
                let width = class.max_width();
                (Form::Scalar(class), 1, Some(width))
            }
            Form::Assert(condition) => {
                conditions = condition.mask();
                (Form::Assert(condition), 0, Some(0))
            }
            Form::Group(group) => {
                conditions = group.body.conditions;
                let (least, most) = (group.body.least_bytes, group.body.most_bytes);
                (Form::Group(group), least, most)
            }
            Form::Repeat(repeat) => {
                conditions = repeat.body.conditions;
                let (least, most) = repeat_bounds(&repeat);
                (Form::Repeat(repeat), least, most)
            }
            Form::Sequence(parts) => {
                let mut least = 0_usize;
                let mut most = Some(0_usize);
                for part in &parts {
                    conditions |= part.conditions;
                    least = least.saturating_add(part.least_bytes);
                    most = most
                        .zip(part.most_bytes)
                        .and_then(|(a, b)| a.checked_add(b));
                }
                (Form::Sequence(parts), least, most)
            }
            Form::Branches(branches) => {
                let mut least = None::<usize>;
                let mut most = Some(0_usize);
                for branch in &branches {
                    conditions |= branch.conditions;
                    let bytes = branch.least_bytes;
                    least = Some(least.map_or(bytes, |known| known.min(bytes)));
                    most = most.zip(branch.most_bytes).map(|(a, b)| a.max(b));
                }
                (Form::Branches(branches), least.unwrap_or(0), most)
            }
        };
        Self {
            form,
            least_bytes,
            most_bytes,
            conditions,
        }
    }

    /// The node for `body` repeated from `fewest` to `most` times, where
    /// `most`, when present, is not below `fewest`.
    ///
    /// A `body` that consumes no bytes is repeated at most once. A greatest
    /// count of zero gives [`Form::Empty`], and counts of exactly one give
    /// `body` itself.
    pub(crate) fn repeated(body: Self, fewest: u32, most: Option<u32>, greedy: bool) -> Self {
        let (fewest, most) = if body.most_bytes == Some(0) {
            (fewest.min(1), Some(most.map_or(1, |count| count.min(1))))
        } else {
            (fewest, most)
        };
        match (fewest, most) {
            (_, Some(0)) => Self::from_form(Form::Empty),
            (1, Some(1)) => body,
            _ => Self::from_form(Form::Repeat(Repeat {
                body: Box::new(body),
                fewest,
                most,
                greedy,
            })),
        }
    }

    /// Appends `scalar` to a [`Form::Text`] node and updates its bounds.
    /// Returns `false`, changing nothing, for every other form.
    #[must_use]
    pub(crate) fn push_scalar(&mut self, scalar: char) -> bool {
        let Form::Text(text) = &mut self.form else {
            return false;
        };
        text.push(scalar);
        self.least_bytes = text.len();
        self.most_bytes = Some(text.len());
        true
    }
}

/// The least and greatest bytes consumed by `repeat`.
fn repeat_bounds(repeat: &Repeat) -> (usize, Option<usize>) {
    let count = |times: u32| usize::try_from(times).unwrap_or(usize::MAX);
    let least = repeat.body.least_bytes.saturating_mul(count(repeat.fewest));
    let most = match (repeat.body.most_bytes, repeat.most) {
        (Some(0), _) | (_, Some(0)) => Some(0),
        (Some(bytes), Some(times)) => usize::try_from(times)
            .ok()
            .and_then(|times| bytes.checked_mul(times)),
        _ => None,
    };
    (least, most)
}

#[cfg(test)]
mod tests {
    use super::{Class, Condition, Form, Group, Term};
    use alloc::boxed::Box;
    use alloc::string::String;
    use alloc::vec;

    fn text(value: &str) -> Term {
        Term::exact(String::from(value))
    }

    fn assert_at(condition: Condition) -> Term {
        Term::from_form(Form::Assert(condition))
    }

    fn bounds(term: &Term) -> (usize, Option<usize>) {
        (term.least_bytes(), term.most_bytes())
    }

    /// A zero greatest count is empty, and exactly one is the operand.
    #[test]
    fn repetition_collapses_trivial_counts() {
        let none = Term::repeated(text("a"), 0, Some(0), true);
        assert!(matches!(none.form(), Form::Empty));
        let once = Term::repeated(text("a"), 1, Some(1), false);
        assert!(matches!(once.form(), Form::Text(value) if value == "a"));
        let kept = Term::repeated(text("a"), 0, Some(1), false);
        assert!(matches!(
            kept.form(),
            Form::Repeat(r) if r.fewest == 0 && r.most == Some(1) && !r.greedy
        ));
    }

    /// An operand that consumes nothing is repeated at most once.
    #[test]
    fn repetition_of_a_zero_width_operand_is_clamped() {
        let edge = || assert_at(Condition::WordEdge);
        let many = Term::repeated(edge(), 3, None, true);
        assert!(matches!(many.form(), Form::Assert(Condition::WordEdge)));
        let any = Term::repeated(edge(), 0, None, true);
        assert!(matches!(
            any.form(),
            Form::Repeat(r) if r.fewest == 0 && r.most == Some(1)
        ));
    }

    /// Lower bounds saturate and upper bounds vanish on overflow.
    #[test]
    fn repetition_bounds_saturate_and_overflow() {
        let inner = Term::repeated(text("ab"), u32::MAX, Some(u32::MAX), true);
        let outer = Term::repeated(inner, u32::MAX, Some(u32::MAX), true);
        assert_eq!(bounds(&outer), (usize::MAX, None));
        let open = Term::repeated(text("ab"), 2, None, true);
        assert_eq!(bounds(&open), (4, None));
    }

    /// Set, sequence, alternative and group bounds follow their parts.
    #[test]
    fn composite_bounds_and_conditions_follow_the_parts() {
        let set = || Term::from_form(Form::Scalar(Class::fixed(&[(0x61, 0x800)])));
        assert_eq!(bounds(&set()), (1, Some(3)));
        let sequence = Term::from_form(Form::Sequence(vec![text("abcd"), set()]));
        assert_eq!(bounds(&sequence), (5, Some(7)));
        assert!(!sequence.has_conditions());
        let branches = Term::from_form(Form::Branches(vec![
            sequence,
            assert_at(Condition::InputEnd),
        ]));
        let group = Term::from_form(Form::Group(Group {
            number: 1,
            label: None,
            body: Box::new(branches),
        }));
        assert_eq!(bounds(&group), (0, Some(7)));
        assert!(group.has_conditions() && group.needs_context());
    }

    /// Only the two start conditions are testable without context.
    #[test]
    fn start_conditions_need_no_context() {
        for condition in [Condition::InputStart, Condition::LfLineStart] {
            let term = assert_at(condition);
            assert!(term.has_conditions() && !term.needs_context());
        }
        assert!(assert_at(Condition::AnyLineStart).needs_context());
        assert!(assert_at(Condition::AsciiNoWordAhead).needs_context());
    }

    /// A text node grows by whole scalars with exact bounds.
    #[test]
    fn only_text_grows() {
        let mut term = text("a");
        assert!(term.push_scalar('é'));
        assert_eq!(bounds(&term), (3, Some(3)));
        let mut empty = text("");
        assert!(!empty.push_scalar('a'));
        assert_eq!(bounds(&empty), (0, Some(0)));
    }
}
