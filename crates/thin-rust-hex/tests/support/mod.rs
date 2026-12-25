// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Inputs, and the rendering every encoder is compared with. The expected
//! digits come from the integer formatting of the standard library, not from
//! this crate.

use std::fmt::Write as _;

/// The digits of `bytes`, two for each byte.
pub(crate) fn digits(bytes: &[u8], upper: bool) -> String {
    let mut text = String::new();
    for byte in bytes {
        // Writing to a `String` never fails.
        let _ = if upper {
            write!(text, "{byte:02X}")
        } else {
            write!(text, "{byte:02x}")
        };
    }
    text
}

/// `len` scattered bytes that depend on `seed` alone.
pub(crate) fn sample(len: usize, seed: u32) -> Vec<u8> {
    (seed..)
        .take(len)
        .map(|at| at.wrapping_mul(0x9e37_79b9).to_be_bytes()[1])
        .collect()
}
