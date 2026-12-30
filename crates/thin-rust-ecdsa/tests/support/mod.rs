// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The keys, messages and signatures of the vectors, from their hexadecimal text.

#![expect(clippy::unwrap_used, reason = "a case fails by a panic")]

/// The `N` bytes that `text` states, as the key and signature types take them.
///
/// # Panics
///
/// When `text` is not hexadecimal or states another number of bytes.
pub(crate) fn hex<const N: usize>(text: &str) -> [u8; N] {
    thin_rust_hex::decode(text).unwrap().try_into().unwrap()
}
