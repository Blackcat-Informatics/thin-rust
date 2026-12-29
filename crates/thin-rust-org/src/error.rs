// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The refusals of the reader.

use core::fmt::{self, Display, Formatter};

use thin_rust_error::StructuredError;

/// Why a source or a list of task words is refused.
///
/// Structured inspection reports the codes `org-input-too-long` (`length`,
/// `limit`), `org-too-many-occurrences` and `org-heading-too-deep` (`offset`,
/// `limit`), `org-too-many-task-words` (`count`, `limit`),
/// `org-task-word-length` (`index`, `length`, `limit`), and
/// `org-undecided-drawer-name` and `org-undecided-directive-name` (`offset`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum OrgError {
    /// The source is longer than the limit.
    InputTooLong {
        /// The length of the source.
        length: usize,
        /// The limit of the caller.
        limit: usize,
    },
    /// The document has more events than the limit.
    TooManyOccurrences {
        /// The offset of the first event beyond the limit.
        offset: usize,
        /// The limit of the caller.
        limit: usize,
    },
    /// A heading has more stars than the limit.
    HeadingTooDeep {
        /// The offset of the first such heading.
        offset: usize,
        /// The limit of the caller.
        limit: usize,
    },
    /// The list of task words is longer than the limit.
    TooManyTaskWords {
        /// The number of words.
        count: usize,
        /// The limit of the caller.
        limit: usize,
    },
    /// A task word is empty or longer than the limit.
    TaskWordLength {
        /// The position of the word in the list.
        index: usize,
        /// The length of the word in bytes.
        length: usize,
        /// The limit of the caller.
        limit: usize,
    },
    /// A line can begin a drawer only if its name is made of word constituents of
    /// the Org mode syntax table, a set that the crate does not decide.
    UndecidedDrawerName {
        /// The offset of the line.
        offset: usize,
    },
    /// A line is a directive only if its name holds no whitespace of Emacs, a set
    /// that the crate does not decide.
    UndecidedDirectiveName {
        /// The offset of the line.
        offset: usize,
    },
}

impl Display for OrgError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match *self {
            Self::InputTooLong { length, limit } => {
                write!(f, "source of {length} bytes exceeds the limit of {limit}")
            }
            Self::TooManyOccurrences { offset, limit } => {
                write!(f, "more than {limit} occurrences at byte {offset}")
            }
            Self::HeadingTooDeep { offset, limit } => {
                write!(f, "heading of more than {limit} stars at byte {offset}")
            }
            Self::TooManyTaskWords { count, limit } => {
                write!(f, "{count} task words exceed the limit of {limit}")
            }
            Self::TaskWordLength {
                index,
                length,
                limit,
            } => write!(
                f,
                "task word {index} has {length} bytes, outside 1 to {limit}"
            ),
            Self::UndecidedDrawerName { offset } => {
                write!(f, "unproved form: drawer name at byte {offset}")
            }
            Self::UndecidedDirectiveName { offset } => {
                write!(f, "unproved form: directive name at byte {offset}")
            }
        }
    }
}

impl core::error::Error for OrgError {}

impl StructuredError for OrgError {
    thin_rust_error::error_visit! {
        InputTooLong { length, limit } => "org-input-too-long" {
            "length" => ByteCount(*length as u128),
            "limit" => ByteCount(*limit as u128),
        },
        TooManyOccurrences { offset, limit } => "org-too-many-occurrences" {
            "offset" => ByteCount(*offset as u128),
            "limit" => Unsigned(*limit as u128),
        },
        HeadingTooDeep { offset, limit } => "org-heading-too-deep" {
            "offset" => ByteCount(*offset as u128),
            "limit" => Unsigned(*limit as u128),
        },
        TooManyTaskWords { count, limit } => "org-too-many-task-words" {
            "count" => Unsigned(*count as u128),
            "limit" => Unsigned(*limit as u128),
        },
        TaskWordLength { index, length, limit } => "org-task-word-length" {
            "index" => Unsigned(*index as u128),
            "length" => ByteCount(*length as u128),
            "limit" => ByteCount(*limit as u128),
        },
        UndecidedDrawerName { offset } => "org-undecided-drawer-name" {
            "offset" => ByteCount(*offset as u128),
        },
        UndecidedDirectiveName { offset } => "org-undecided-directive-name" {
            "offset" => ByteCount(*offset as u128),
        },
    }
}
