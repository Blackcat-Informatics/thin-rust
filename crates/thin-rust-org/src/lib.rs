// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Syntax events for Org documents, each with the bytes of the source that it covers.
//!
//! [`parse`] reads headings, planning lines, directives, comments, drawers and
//! property drawers, table rows and table.el tables, list items with their
//! counters and checkboxes, dynamic blocks, opaque blocks, bracket and attachment
//! links, citations and timestamps. Everything else is text.
//!
//! - **Coverage.** The ranges of the events cover every byte of the source once,
//!   in order, so the slices of the source that they name give it back.
//! - **Syntax only.** The crate evaluates nothing, checks no calendar date and
//!   writes no Org.
//! - **Limits.** The caller sets each of the [`Limits`], and none has a default.
//!
//! # Unproved forms
//!
//! Two character sets of the profile are held until their origin is reviewed: the
//! word constituents of the Org mode syntax table, which make up drawer names, and
//! the whitespace syntax of Emacs. The crate puts no other set in their place. It
//! reads what is the same under either set and refuses the rest.
//!
//! - **Drawer names.** `PROPERTIES`, `LOGBOOK` and names of `-` and `_` alone
//!   begin a drawer. Any other line `:name:` without a space or a tab in the name,
//!   with an end line that would close it, is refused with
//!   [`OrgError::UndecidedDrawerName`].
//! - **Directive names.** A name of visible ASCII characters is a directive, and a
//!   name with a space or a tab is none. Any other name before a colon is refused
//!   with [`OrgError::UndecidedDirectiveName`].
//!
//! The general categories of tag characters come from `thin-rust-regex`. The crate
//! links `core` and `alloc` only, and it does not recurse.

#![forbid(unsafe_code)]
#![no_std]

extern crate alloc;
#[cfg(test)]
extern crate std;

mod chars;
mod ends;
mod error;
mod event;
mod heading;
mod inline;
mod line;
mod reader;
#[cfg(test)]
mod work;

use alloc::vec::Vec;

pub use error::OrgError;
pub use event::{Checkbox, Event, EventKind, Planning};

/// The sizes that [`parse`] accepts. No limit has a default, and a value equal to
/// a limit is accepted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// The most bytes in the source.
    pub length: usize,
    /// The most events.
    pub occurrences: usize,
    /// The most stars of a heading.
    pub level: usize,
    /// The most task words in the list of the caller.
    pub task_words: usize,
    /// The most bytes in one task word. A word has at least one.
    pub task_word_length: usize,
}

/// Reads a document.
///
/// `task_words` lists the words that mark a heading as a task, such as `TODO`.
/// They are compared byte for byte.
///
/// ```
/// use thin_rust_org::{EventKind, Limits, parse};
///
/// let limits = Limits {
///     length: 1024,
///     occurrences: 64,
///     level: 8,
///     task_words: 4,
///     task_word_length: 16,
/// };
/// let source = "* TODO Read [[https://example.com][this]]\n";
/// let events = parse(source, &["TODO"], limits)?;
/// let paths: Vec<&str> = events
///     .iter()
///     .filter_map(|event| match &event.kind {
///         EventKind::Link { path, .. } => Some(&source[path.clone()]),
///         _ => None,
///     })
///     .collect();
/// assert_eq!(paths, ["https://example.com"]);
/// # Ok::<(), thin_rust_org::OrgError>(())
/// ```
///
/// # Errors
/// Refuses a list of task words or a source that exceeds one of `limits`, and a
/// source with a form that the crate does not decide, as the crate documentation
/// states under unproved forms.
pub fn parse<S: AsRef<str>>(
    source: &str,
    task_words: &[S],
    limits: Limits,
) -> Result<Vec<Event>, OrgError> {
    if task_words.len() > limits.task_words {
        return Err(OrgError::TooManyTaskWords {
            count: task_words.len(),
            limit: limits.task_words,
        });
    }
    for (index, word) in task_words.iter().enumerate() {
        let length = word.as_ref().len();
        if length == 0 || length > limits.task_word_length {
            return Err(OrgError::TaskWordLength {
                index,
                length,
                limit: limits.task_word_length,
            });
        }
    }
    if source.len() > limits.length {
        return Err(OrgError::InputTooLong {
            length: source.len(),
            limit: limits.length,
        });
    }
    reader::read(source, task_words, limits)
}
