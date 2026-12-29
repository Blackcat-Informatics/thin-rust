// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The refusals of the reader.

use core::fmt::{self, Display, Formatter};

use thin_rust_error::StructuredError;

/// Which limit of the caller a source exceeds.
///
/// Structured inspection reports the code `markdown-input-too-long` (`length`,
/// `limit`) and, each with `offset` and `limit`, `markdown-too-deep`,
/// `markdown-too-many-definitions` and `markdown-too-many-nodes`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum MarkdownError {
    /// The source is longer than the limit.
    InputTooLong {
        /// The length of the source.
        length: usize,
        /// The limit of the caller.
        limit: usize,
    },
    /// More nodes are open at once than the limit.
    TooDeep {
        /// The offset of a node beyond the limit.
        offset: usize,
        /// The limit of the caller.
        limit: usize,
    },
    /// The source has more link reference definitions than the limit.
    TooManyDefinitions {
        /// The offset of the first definition beyond the limit.
        offset: usize,
        /// The limit of the caller.
        limit: usize,
    },
    /// The document has more nodes than the limit.
    TooManyNodes {
        /// The offset of a node beyond the limit.
        offset: usize,
        /// The limit of the caller.
        limit: usize,
    },
}

impl Display for MarkdownError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match *self {
            Self::InputTooLong { length, limit } => {
                write!(f, "source of {length} bytes exceeds the limit of {limit}")
            }
            Self::TooDeep { offset, limit } => {
                write!(f, "more than {limit} nodes are open at byte {offset}")
            }
            Self::TooManyDefinitions { offset, limit } => write!(
                f,
                "more than {limit} link reference definitions at byte {offset}"
            ),
            Self::TooManyNodes { offset, limit } => {
                write!(f, "more than {limit} nodes at byte {offset}")
            }
        }
    }
}

impl core::error::Error for MarkdownError {}

impl StructuredError for MarkdownError {
    thin_rust_error::error_visit! {
        InputTooLong { length, limit } => "markdown-input-too-long" {
            "length" => ByteCount(*length as u128),
            "limit" => ByteCount(*limit as u128),
        },
        TooDeep { offset, limit } => "markdown-too-deep" {
            "offset" => ByteCount(*offset as u128),
            "limit" => Unsigned(*limit as u128),
        },
        TooManyDefinitions { offset, limit } => "markdown-too-many-definitions" {
            "offset" => ByteCount(*offset as u128),
            "limit" => Unsigned(*limit as u128),
        },
        TooManyNodes { offset, limit } => "markdown-too-many-nodes" {
            "offset" => ByteCount(*offset as u128),
            "limit" => Unsigned(*limit as u128),
        },
    }
}
