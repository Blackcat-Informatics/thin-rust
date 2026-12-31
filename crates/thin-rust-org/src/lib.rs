// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Syntax events for Org documents, each with the bytes of the source that it covers.
//!
//! [`parse`] reads a document into [`Event`] values under [`Limits`] that the
//! caller sets. The ranges of the events cover every byte of the source once, in
//! order. [`Reader::visit`] gives the same events to a visitor one by one, without the
//! list. The crate writes no Org, evaluates nothing and checks no calendar.
//!
//! The README defines the profile of Org that the crate reads. A spelling that the
//! profile leaves undecided is refused with its offset, and no events are returned.
//!
//! ```
//! use thin_rust_org::{EventKind, Limits, parse};
//!
//! let limits = Limits {
//!     source_bytes: 1 << 20,
//!     occurrences: 10_000,
//!     heading_level: 16,
//!     task_words: 8,
//!     task_word_bytes: 32,
//! };
//! let source = "* TODO Read [[notes.org][the notes]]\n";
//! let events = parse(source, &["TODO", "DONE"], limits)?;
//! let EventKind::Heading { level, title, parent } = &events[0].kind else {
//!     unreachable!("the line starts with a star and a space");
//! };
//! assert_eq!((*level, *parent), (1, None));
//! assert_eq!(&source[title.clone()], "Read [[notes.org][the notes]]");
//! assert_eq!(events[1].kind, EventKind::TaskWord { index: 0 });
//! # Ok::<(), thin_rust_org::OrgError>(())
//! ```

#![forbid(unsafe_code)]
#![no_std]

extern crate alloc;
#[cfg(test)]
extern crate std;

mod error;
mod event;
mod inline;
mod reader;
mod scan;
mod tags;

pub use error::{OrgError, VisitError};
pub use event::{Checkbox, Event, EventKind, PlanningKeyword, Priority};
pub use reader::Reader;

use alloc::vec::Vec;
use core::convert::Infallible;

/// The bounds of one document. The crate sets no default.
///
/// Every bound is inclusive: a value equal to it is accepted and the next value
/// is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// The length of the source in bytes, with a byte order mark.
    pub source_bytes: usize,
    /// The number of events.
    pub occurrences: usize,
    /// The level of a heading, which is its number of stars.
    pub heading_level: usize,
    /// The number of task words in the caller's list.
    pub task_words: usize,
    /// The length of one task word in bytes. A task word has at least one byte.
    pub task_word_bytes: usize,
}

/// Read `source` into events that cover each of its bytes once, in order.
///
/// `task_words` are the words that a heading may have in front of its title, such
/// as `TODO`. A word matches byte for byte, up to a space or the end of the line, so
/// one that contains a space or a line ending never matches. The first of two equal
/// words counts.
///
/// The ranges of the events, and the ranges inside their kinds, are byte offsets
/// into `source` on character boundaries. An empty source has no events.
///
/// # Errors
///
/// - [`OrgError::SourceTooLong`], [`OrgError::TooManyTaskWords`],
///   [`OrgError::EmptyTaskWord`] and [`OrgError::TaskWordTooLong`] before anything
///   is read.
/// - Otherwise the first in the order of the events: an event beyond
///   [`Limits::occurrences`], a heading beyond [`Limits::heading_level`], or a
///   spelling that the profile leaves undecided. The text before a refused form is an
///   event before it. A refused form is not an event, so its refusal is the error
///   where the events before it reach the limit exactly, and a heading that is too
///   deep and also the first event beyond the limit gives
///   [`OrgError::HeadingTooDeep`].
///
/// No error comes with events.
pub fn parse<S: AsRef<str>>(
    source: &str,
    task_words: &[S],
    limits: Limits,
) -> Result<Vec<Event>, OrgError> {
    reader::check_length(source, limits)?;
    let mut events = Vec::new();
    let visited = Reader::new(task_words, limits)?.visit(source, |event| {
        events.push(event);
        Ok::<(), Infallible>(())
    });
    match visited {
        Ok(()) => Ok(events),
        Err(VisitError::Input(error)) => Err(error),
    }
}
