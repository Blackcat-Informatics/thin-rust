// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Decodes arbitrary bytes under fixed limits. A decode must not panic, must
//! stay within its output limit, and must give the same bytes or the same
//! refusal when repeated.

#![no_main]

use libfuzzer_sys::fuzz_target;
use thin_rust_zstd::{DecodeLimits, decompress};

const LIMITS: DecodeLimits = DecodeLimits {
    window: 1 << 20,
    output: 1 << 20,
};

fuzz_target!(|data: &[u8]| {
    let first = decompress(data, LIMITS);
    let second = decompress(data, LIMITS);
    assert_eq!(first, second, "a decode is deterministic");
    if let Ok(bytes) = first {
        assert!(bytes.len() as u64 <= LIMITS.output, "output stays within its limit");
    }
});
