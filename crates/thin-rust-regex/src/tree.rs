// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! What a pattern means, as a tree for programs to walk.
//!
//! The tree carries no flag, escape or set operator: each has had its effect on
//! the nodes before a reader sees them. A node is a [`Term`], which pairs a
//! [`Form`] with a summary of the whole subtree under it.

use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;

pub use crate::class::Class;

/// A test of a position that uses up no input.
///
/// Variants named `Ascii…` judge word characters by ASCII alone; the other word
/// tests judge them by Unicode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Condition {
    /// A line stops here; CR, LF and the pair CRLF all terminate lines.
    AnyLineEnd,
    /// A line begins here; CR, LF and the pair CRLF all terminate lines.
    AnyLineStart,
    /// What follows, if anything, is not an ASCII word character.
    AsciiNoWordAhead,
    /// What precedes, if anything, is not an ASCII word character.
    AsciiNoWordBehind,
    /// Anywhere except an ASCII word boundary.
    AsciiNotWordEdge,
    /// An ASCII word finishes here.
    AsciiWordCloses,
    /// An ASCII word begins or finishes here.
    AsciiWordEdge,
    /// An ASCII word begins here.
    AsciiWordOpens,
    /// Nothing of the input is left.
    InputEnd,
    /// Nothing of the input has gone by.
    InputStart,
    /// A line stops here; only LF terminates lines.
    LfLineEnd,
    /// A line begins here; only LF terminates lines.
    LfLineStart,
    /// What follows, if anything, is not a word character.
    NoWordAhead,
    /// What precedes, if anything, is not a word character.
    NoWordBehind,
    /// Anywhere except a word boundary.
    NotWordEdge,
    /// A word finishes here.
    WordCloses,
    /// A word begins or finishes here.
    WordEdge,
    /// A word begins here.
    WordOpens,
}

impl Condition {
    /// The set that holds this condition alone.
    const fn mask(self) -> u32 {
        1 << self.slot()
    }

    /// This condition's own small number. The numbers run from zero without
    /// gaps and stay under 32, which lets a `u32` hold any set of conditions
    /// with `1 << slot` standing for one member. Which condition gets which
    /// number is not part of the contract.
    #[must_use]
    pub const fn slot(self) -> u32 {
        self as u32
    }
}

/// A parenthesised part whose matched span is reported.
#[derive(Debug)]
pub struct Group {
    /// The pattern inside the parentheses.
    pub body: Box<Term>,
    /// The name the pattern gives this group, when it gives one.
    pub label: Option<String>,
    /// Position of this group's `(` among those of all recorded groups; the
    /// first is 1. A tree may skip numbers, since a part repeated zero times
    /// is left out of it.
    pub number: u32,
}

/// A part that matches several times in a row.
#[derive(Debug)]
pub struct Repeat {
    /// What each round matches.
    pub body: Box<Term>,
    /// Rounds that a match cannot do without.
    pub fewest: u32,
    /// Whether another round is preferred over stopping.
    pub greedy: bool,
    /// Cap on the rounds, never under `fewest`; `None` sets no cap.
    pub most: Option<u32>,
}

/// Which kind of node a [`Term`] is, with that kind's content.
#[derive(Debug)]
pub enum Form {
    /// Holds only where its [`Condition`] does, and uses up no input.
    Assert(Condition),
    /// A choice: earlier entries take priority, as written in the pattern.
    Branches(Vec<Term>),
    /// Matches without using any input.
    Empty,
    /// A part whose span is reported.
    Group(Group),
    /// A counted loop.
    Repeat(Repeat),
    /// Any single member of the set.
    Scalar(Class),
    /// Each entry in turn, the next starting where the last stopped.
    Sequence(Vec<Term>),
    /// These very characters; never an empty string.
    Text(String),
}

/// One node of the tree.
///
/// Its length limits and its record of conditions describe the whole subtree
/// that it heads.
#[derive(Debug)]
pub struct Term {
    conditions: u32,
    form: Form,
    least_bytes: usize,
    most_bytes: Option<usize>,
}

impl Term {
    /// The node that matches `text` as written. An empty string gives
    /// [`Form::Empty`], any other [`Form::Text`].
    #[must_use]
    pub fn exact(text: String) -> Self {
        Self::from_form(Form::Text(text))
    }

    /// Borrows the node's content.
    #[must_use]
    pub fn form(&self) -> &Form {
        &self.form
    }

    /// Wraps `form` in a node and derives the summary of its subtree. A
    /// [`Form::Text`] without characters turns into [`Form::Empty`].
    pub(crate) fn from_form(form: Form) -> Self {
        let mut conditions = 0;
        let (form, least_bytes, most_bytes) = match form {
            Form::Assert(condition) => {
                conditions = condition.mask();
                (Form::Assert(condition), 0, Some(0))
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
            Form::Empty => (Form::Empty, 0, Some(0)),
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
            Form::Scalar(class) => {
                let width = class.max_width();
                (Form::Scalar(class), 1, Some(width))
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
            Form::Text(text) if text.is_empty() => (Form::Empty, 0, Some(0)),
            Form::Text(text) => {
                let len = text.len();
                (Form::Text(text), len, Some(len))
            }
        };
        Self {
            conditions,
            form,
            least_bytes,
            most_bytes,
        }
    }

    /// True when a [`Condition`] sits anywhere in the subtree.
    #[must_use]
    pub fn has_conditions(&self) -> bool {
        self.conditions != 0
    }

    /// Gives up the node and hands its content, children and strings included,
    /// to the caller.
    #[must_use]
    pub fn into_form(self) -> Form {
        self.form
    }

    /// No match is shorter than this many bytes. A sum or product too large
    /// for `usize` is held at `usize::MAX`.
    #[must_use]
    pub fn least_bytes(&self) -> usize {
        self.least_bytes
    }

    /// No match is longer than this many bytes. `None` means that lengths have
    /// no ceiling, or one too large for `usize`.
    #[must_use]
    pub fn most_bytes(&self) -> Option<usize> {
        self.most_bytes
    }

    /// Whether a matcher has to look around to decide this subtree. That is so
    /// when it holds any test besides [`Condition::InputStart`] and
    /// [`Condition::LfLineStart`].
    #[must_use]
    pub fn needs_context(&self) -> bool {
        let free = Condition::InputStart.mask() | Condition::LfLineStart.mask();
        self.conditions & !free != 0
    }

    /// Adds `scalar` to the end of a [`Form::Text`] node, keeping its length
    /// limits exact, and returns `true`. Any other node is left as it is and
    /// the answer is `false`.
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

    /// Loops `body` between `fewest` and `most` rounds, in the simplest shape
    /// that does so. The caller keeps `most`, if given, at `fewest` or above.
    ///
    /// Rounds beyond the first add nothing to a `body` that uses no input, so
    /// both counts are cut to one for it. No rounds at all leaves
    /// [`Form::Empty`]; exactly one round leaves `body` as it was.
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
                greedy,
                most,
            })),
        }
    }
}

/// The shortest and longest match of `repeat`, in bytes.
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

    /// Loops of no round or of one round leave no loop node behind.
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

    /// A body that uses no input loops no more than once.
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

    /// Too large a product pins the floor and drops the ceiling.
    #[test]
    fn repetition_bounds_saturate_and_overflow() {
        let inner = Term::repeated(text("ab"), u32::MAX, Some(u32::MAX), true);
        let outer = Term::repeated(inner, u32::MAX, Some(u32::MAX), true);
        assert_eq!(bounds(&outer), (usize::MAX, None));
        let open = Term::repeated(text("ab"), 2, None, true);
        assert_eq!(bounds(&open), (4, None));
    }

    /// Nodes with children derive their summary from those children.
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
            body: Box::new(branches),
            label: None,
            number: 1,
        }));
        assert_eq!(bounds(&group), (0, Some(7)));
        assert!(group.has_conditions() && group.needs_context());
    }

    /// Start of input and start of an LF line are decided without looking
    /// around.
    #[test]
    fn start_conditions_need_no_context() {
        for condition in [Condition::InputStart, Condition::LfLineStart] {
            let term = assert_at(condition);
            assert!(term.has_conditions() && !term.needs_context());
        }
        assert!(assert_at(Condition::AnyLineStart).needs_context());
        assert!(assert_at(Condition::AsciiNoWordAhead).needs_context());
    }

    /// Appending a character keeps both length limits exact.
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
