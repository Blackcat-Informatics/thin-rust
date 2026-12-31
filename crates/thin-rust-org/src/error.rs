// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The refusals of the reader.

use core::fmt;

use thin_rust_error::{StructuredError, VisitMessages, error_visit};

/// Why a source or a list of task words is refused.
///
/// Every variant has the offset of the input that caused it, which
/// [`offset`](Self::offset) returns. It counts bytes of the source, except for the
/// three refusals of the task words, where it is a position in the caller's list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrgError {
    /// The source has more bytes than the limit.
    SourceTooLong {
        /// The length of the source.
        length: usize,
        /// The limit.
        limit: usize,
        /// The first byte beyond the limit. It can lie inside a character.
        offset: usize,
    },
    /// The document has more events than the limit.
    TooManyOccurrences {
        /// The limit.
        limit: usize,
        /// The start of the first event beyond the limit.
        offset: usize,
    },
    /// A heading has more stars than the limit.
    HeadingTooDeep {
        /// The level of the heading.
        level: usize,
        /// The limit.
        limit: usize,
        /// The start of the heading.
        offset: usize,
    },
    /// The list of task words is longer than the limit.
    TooManyTaskWords {
        /// The length of the list.
        count: usize,
        /// The limit.
        limit: usize,
        /// The position in the list of the first word beyond the limit.
        offset: usize,
    },
    /// A task word has no bytes.
    EmptyTaskWord {
        /// The position of the word in the list.
        offset: usize,
    },
    /// A task word has more bytes than the limit.
    TaskWordTooLong {
        /// The length of the word.
        length: usize,
        /// The limit.
        limit: usize,
        /// The position of the word in the list.
        offset: usize,
    },
    /// A form has a spelling that the profile in the README leaves undecided.
    UndecidedSpelling {
        /// The start of the part that no accepted spelling allows.
        offset: usize,
    },
    /// The name of a drawer is not `PROPERTIES`, not `LOGBOOK` and not made of `-` and
    /// `_` alone. The name of an end line that could open a drawer is one of these.
    UndecidedDrawerName {
        /// The first byte of the name.
        offset: usize,
    },
    /// The name of a directive has a character that is not visible ASCII.
    UndecidedDirectiveName {
        /// The first byte of the name.
        offset: usize,
    },
    /// The name of a block is neither `COMMENT` nor `src` in any letter case.
    UndecidedBlockName {
        /// The first byte of the name.
        offset: usize,
    },
    /// The name of a property has a character that is not visible ASCII, where the
    /// lines around it form a property drawer.
    UndecidedPropertyName {
        /// The first byte of the name.
        offset: usize,
    },
}

impl OrgError {
    /// The offset of the input that caused the refusal.
    #[must_use]
    pub const fn offset(&self) -> usize {
        match *self {
            Self::SourceTooLong { offset, .. }
            | Self::TooManyOccurrences { offset, .. }
            | Self::HeadingTooDeep { offset, .. }
            | Self::TooManyTaskWords { offset, .. }
            | Self::EmptyTaskWord { offset }
            | Self::TaskWordTooLong { offset, .. }
            | Self::UndecidedSpelling { offset }
            | Self::UndecidedDrawerName { offset }
            | Self::UndecidedDirectiveName { offset }
            | Self::UndecidedBlockName { offset }
            | Self::UndecidedPropertyName { offset } => offset,
        }
    }
}

impl fmt::Display for OrgError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SourceTooLong { length, limit, .. } => {
                write!(f, "the source has {length} bytes, the limit is {limit}")
            }
            Self::TooManyOccurrences { limit, offset } => {
                write!(f, "more than {limit} events, at byte {offset}")
            }
            Self::HeadingTooDeep {
                level,
                limit,
                offset,
            } => write!(
                f,
                "a heading of level {level} at byte {offset}, the limit is {limit}"
            ),
            Self::TooManyTaskWords { count, limit, .. } => {
                write!(f, "{count} task words, the limit is {limit}")
            }
            Self::EmptyTaskWord { offset } => write!(f, "task word {offset} is empty"),
            Self::TaskWordTooLong {
                length,
                limit,
                offset,
            } => write!(
                f,
                "task word {offset} has {length} bytes, the limit is {limit}"
            ),
            Self::UndecidedSpelling { offset } => {
                write!(f, "an undecided spelling at byte {offset}")
            }
            Self::UndecidedDrawerName { offset } => {
                write!(f, "an undecided drawer name at byte {offset}")
            }
            Self::UndecidedDirectiveName { offset } => {
                write!(f, "an undecided directive name at byte {offset}")
            }
            Self::UndecidedBlockName { offset } => {
                write!(f, "an undecided block name at byte {offset}")
            }
            Self::UndecidedPropertyName { offset } => {
                write!(f, "an undecided property name at byte {offset}")
            }
        }
    }
}

impl core::error::Error for OrgError {}

/// The codes start with `org.`. A length in bytes is a byte count, and every other
/// field is an unsigned number.
impl StructuredError for OrgError {
    error_visit! {
        SourceTooLong { length, limit, offset } => "org.source-too-long" {
            "length" => ByteCount(*length as u128),
            "limit" => ByteCount(*limit as u128),
            "offset" => Unsigned(*offset as u128),
        },
        TooManyOccurrences { limit, offset } => "org.too-many-occurrences" {
            "limit" => Unsigned(*limit as u128),
            "offset" => Unsigned(*offset as u128),
        },
        HeadingTooDeep { level, limit, offset } => "org.heading-too-deep" {
            "level" => Unsigned(*level as u128),
            "limit" => Unsigned(*limit as u128),
            "offset" => Unsigned(*offset as u128),
        },
        TooManyTaskWords { count, limit, offset } => "org.too-many-task-words" {
            "count" => Unsigned(*count as u128),
            "limit" => Unsigned(*limit as u128),
            "offset" => Unsigned(*offset as u128),
        },
        EmptyTaskWord { offset } => "org.empty-task-word" {
            "offset" => Unsigned(*offset as u128),
        },
        TaskWordTooLong { length, limit, offset } => "org.task-word-too-long" {
            "length" => ByteCount(*length as u128),
            "limit" => ByteCount(*limit as u128),
            "offset" => Unsigned(*offset as u128),
        },
        UndecidedSpelling { offset } => "org.undecided-spelling" {
            "offset" => Unsigned(*offset as u128),
        },
        UndecidedDrawerName { offset } => "org.undecided-drawer-name" {
            "offset" => Unsigned(*offset as u128),
        },
        UndecidedDirectiveName { offset } => "org.undecided-directive-name" {
            "offset" => Unsigned(*offset as u128),
        },
        UndecidedBlockName { offset } => "org.undecided-block-name" {
            "offset" => Unsigned(*offset as u128),
        },
        UndecidedPropertyName { offset } => "org.undecided-property-name" {
            "offset" => Unsigned(*offset as u128),
        },
    }
}

/// A refused source, or the error of the visitor unchanged.
pub type VisitError<E> = thin_rust_error::VisitError<OrgError, E>;

impl VisitMessages for OrgError {
    const INPUT: &'static str = "the Org source was refused";
    const VISITOR: &'static str = "the visitor refused an event";
}
