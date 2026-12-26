// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! What the test files share.

pub(crate) mod official;

/// The input of the official vectors: byte `i` is `i % 251`.
pub(crate) fn counted(len: usize) -> Vec<u8> {
    (0..251).cycle().take(len).collect()
}
