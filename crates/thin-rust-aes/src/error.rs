// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Why an operation or a choice of the form was refused.

use core::fmt::{self, Display, Formatter};

use thin_rust_error::{ErrorVisitor, StructuredError};

/// Why a message was not sealed or not opened.
///
/// Structured inspection reports the codes `aes-length` and `aes-authentication`,
/// which have no field. The error does not say which part of a message differs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Error {
    /// The text is longer than `P_MAX` of the mode, or the associated data are
    /// longer than its `A_MAX`, or a combined buffer cannot hold the tag.
    Length,
    /// The tag does not belong to the key, the nonce, the associated data and the
    /// ciphertext.
    Authentication,
}

impl Display for Error {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Length => "invalid text, associated data or tag space length",
            Self::Authentication => "the tag does not match the message",
        })
    }
}

impl core::error::Error for Error {}

impl StructuredError for Error {
    thin_rust_error::error_visit! {
        Length => "aes-length" {},
        Authentication => "aes-authentication" {},
    }
}

/// This build or this processor cannot run the [`Backend`](crate::Backend) that the
/// caller named.
///
/// Structured inspection reports the code `aes-backend-unavailable`, which has no
/// field.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BackendUnavailable;

impl Display for BackendUnavailable {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str("this build or this processor cannot run the named backend")
    }
}

impl core::error::Error for BackendUnavailable {}

impl StructuredError for BackendUnavailable {
    fn visit<'error>(&'error self, visitor: &mut dyn ErrorVisitor<'error>) {
        visitor.variant("aes-backend-unavailable");
    }
}
