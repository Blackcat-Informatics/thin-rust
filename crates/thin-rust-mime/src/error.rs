// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The refusals of the reader and of a field value.

use core::fmt::{self, Display, Formatter};

use thin_rust_error::StructuredError;

/// Why a message was refused. Offsets count from the start of the message.
///
/// Structured inspection reports the code `mime-message-too-long` (`length`,
/// `limit`) and, each with `offset`, `mime-line-too-long`, `mime-too-many-fields`, `mime-too-deep`, `mime-invalid-field`, `mime-unterminated-field`, `mime-duplicate-field`, `mime-invalid-boundary` and `mime-encoded-composite`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum MimeError {
    /// The message is longer than the limit.
    MessageTooLong {
        /// The length of the message.
        length: usize,
        /// The limit of the caller.
        limit: usize,
    },
    /// A line of a header section is longer than the limit.
    LineTooLong {
        /// The offset of the first byte beyond the limit.
        offset: usize,
    },
    /// An entity has more header fields than the limit.
    TooManyFields {
        /// The offset of the first field beyond the limit.
        offset: usize,
    },
    /// An entity with parts needs more storage than the caller lent.
    TooDeep {
        /// The offset of the content of that entity.
        offset: usize,
    },
    /// A header line is not a field name, a colon and a body.
    InvalidField {
        /// The offset of the first byte that does not fit.
        offset: usize,
    },
    /// The message ends inside a header field.
    UnterminatedField {
        /// The length of the message.
        offset: usize,
    },
    /// An entity has a second Content-Type or Content-Transfer-Encoding.
    DuplicateField {
        /// The offset of the second field.
        offset: usize,
    },
    /// A multipart entity does not have exactly one valid boundary, or repeats one
    /// of an open multipart.
    InvalidBoundary {
        /// The offset of its Content-Type field.
        offset: usize,
    },
    /// A multipart or `message/rfc822` entity names base64 or quoted-printable.
    EncodedComposite {
        /// The offset of its Content-Transfer-Encoding field.
        offset: usize,
    },
}

impl Display for MimeError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match *self {
            Self::MessageTooLong { length, limit } => {
                write!(f, "message of {length} bytes exceeds the limit of {limit}")
            }
            Self::LineTooLong { offset } => write!(f, "header line is too long at byte {offset}"),
            Self::TooManyFields { offset } => write!(f, "too many header fields at byte {offset}"),
            Self::TooDeep { offset } => write!(f, "entities nest too deeply at byte {offset}"),
            Self::InvalidField { offset } => {
                write!(f, "header field is malformed at byte {offset}")
            }
            Self::UnterminatedField { offset } => {
                write!(f, "message ends inside a header field at byte {offset}")
            }
            Self::DuplicateField { offset } => {
                write!(f, "second field of the same name at byte {offset}")
            }
            Self::InvalidBoundary { offset } => write!(
                f,
                "multipart boundary is missing or invalid in the field at byte {offset}"
            ),
            Self::EncodedComposite { offset } => write!(
                f,
                "entity with parts is encoded by the field at byte {offset}"
            ),
        }
    }
}

impl core::error::Error for MimeError {}

impl StructuredError for MimeError {
    thin_rust_error::error_visit! {
        MessageTooLong { length, limit } => "mime-message-too-long" {
            "length" => ByteCount(*length as u128),
            "limit" => ByteCount(*limit as u128),
        },
        LineTooLong { offset } => "mime-line-too-long" {
            "offset" => ByteCount(*offset as u128),
        },
        TooManyFields { offset } => "mime-too-many-fields" {
            "offset" => ByteCount(*offset as u128),
        },
        TooDeep { offset } => "mime-too-deep" {
            "offset" => ByteCount(*offset as u128),
        },
        InvalidField { offset } => "mime-invalid-field" {
            "offset" => ByteCount(*offset as u128),
        },
        UnterminatedField { offset } => "mime-unterminated-field" {
            "offset" => ByteCount(*offset as u128),
        },
        DuplicateField { offset } => "mime-duplicate-field" {
            "offset" => ByteCount(*offset as u128),
        },
        InvalidBoundary { offset } => "mime-invalid-boundary" {
            "offset" => ByteCount(*offset as u128),
        },
        EncodedComposite { offset } => "mime-encoded-composite" {
            "offset" => ByteCount(*offset as u128),
        },
    }
}

/// Why the body of a structured field was refused. Offsets count from the start
/// of that body.
///
/// Structured inspection reports the codes `mime-value-unexpected`, `mime-value-unclosed-comment` and
/// `mime-value-unclosed-string`, each with `offset`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ValueError {
    /// A byte does not fit the grammar, or the value ends too early.
    Unexpected {
        /// The offset of the byte, or the length of the value.
        offset: usize,
    },
    /// A comment has no closing parenthesis.
    UnclosedComment {
        /// The offset of its opening parenthesis.
        offset: usize,
    },
    /// A quoted string has no closing quote.
    UnclosedString {
        /// The offset of its opening quote.
        offset: usize,
    },
}

impl Display for ValueError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match *self {
            Self::Unexpected { offset } => write!(f, "field value is malformed at byte {offset}"),
            Self::UnclosedComment { offset } => {
                write!(f, "comment opened at byte {offset} is not closed")
            }
            Self::UnclosedString { offset } => {
                write!(f, "quoted string opened at byte {offset} is not closed")
            }
        }
    }
}

impl core::error::Error for ValueError {}

impl StructuredError for ValueError {
    thin_rust_error::error_visit! {
        Unexpected { offset } => "mime-value-unexpected" {
            "offset" => ByteCount(*offset as u128),
        },
        UnclosedComment { offset } => "mime-value-unclosed-comment" {
            "offset" => ByteCount(*offset as u128),
        },
        UnclosedString { offset } => "mime-value-unclosed-string" {
            "offset" => ByteCount(*offset as u128),
        },
    }
}
