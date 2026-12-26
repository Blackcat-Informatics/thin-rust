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
