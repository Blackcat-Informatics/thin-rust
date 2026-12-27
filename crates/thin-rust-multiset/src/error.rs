// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The refusals of a change to the population.

use core::fmt;

/// A refused change of the population. The multiset is unchanged.
///
/// The codes that structured inspection reports are `hash-multiset-overflow`
/// and `hash-multiset-underflow`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MultisetError {
    /// The new population would exceed `u128::MAX`.
    Overflow {
        /// The population before the operation.
        before: u128,
        /// The number of members to add.
        added: u128,
    },
    /// More members were to leave than there are.
    Underflow {
        /// The population before the operation.
        before: u128,
        /// The number of members to remove.
        removed: u128,
    },
}

impl thin_rust_error::StructuredError for MultisetError {
    thin_rust_error::error_visit! {
        Overflow { before, added } => "hash-multiset-overflow" {
            "before" => Unsigned(*before), "added" => Unsigned(*added),
        },
        Underflow { before, removed } => "hash-multiset-underflow" {
            "before" => Unsigned(*before), "removed" => Unsigned(*removed),
        },
    }
}

impl fmt::Display for MultisetError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Overflow { before, added } => {
                write!(out, "multiset population overflow: {before} plus {added}")
            }
            Self::Underflow { before, removed } => {
                write!(
                    out,
                    "multiset population underflow: {before} minus {removed}"
                )
            }
        }
    }
}

impl core::error::Error for MultisetError {}

/// A checked sorted preimage could not be completed.
///
/// Structured inspection reports `hash-multiset-descending` with the
/// unsigned `index`, `hash-multiset-count-overflow` without fields, or
/// `hash-multiset-sink` with the sink error as `cause`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum SortedError<E> {
    /// A member compares below the one before it.
    Descending {
        /// Zero-based position of the first descending member.
        index: u128,
    },
    /// The stream holds more than `u128::MAX` members.
    Overflow,
    /// The sink refused part of the encoding.
    Sink(E),
}

impl<E: fmt::Display> fmt::Display for SortedError<E> {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Descending { index } => {
                write!(out, "member at index {index} precedes the previous member")
            }
            Self::Overflow => out.write_str("sorted member count exceeds u128::MAX"),
            Self::Sink(error) => write!(out, "cannot write sorted preimage: {error}"),
        }
    }
}

impl<E: core::error::Error + 'static> core::error::Error for SortedError<E> {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::Sink(error) => Some(error),
            _ => None,
        }
    }
}

impl<E: thin_rust_error::StructuredError> thin_rust_error::StructuredError for SortedError<E> {
    thin_rust_error::error_visit! {
        Descending { index } => "hash-multiset-descending" { "index" => Unsigned(*index) },
        Overflow => "hash-multiset-count-overflow" {},
        Sink(cause) => "hash-multiset-sink" { "cause" => Cause(cause) },
    }
}
