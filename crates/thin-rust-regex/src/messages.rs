// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Texts of pattern errors.

/// A group has an opening parenthesis and no closing one.
pub(crate) const UNCLOSED_GROUP: &str = "group is missing its closing parenthesis";

/// A bracketed set has an opening bracket and no closing one.
pub(crate) const UNCLOSED_SET: &str = "bracketed set is missing its closing bracket";
