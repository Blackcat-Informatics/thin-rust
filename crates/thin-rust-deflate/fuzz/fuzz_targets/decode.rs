// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Decodes arbitrary bytes as gzip members under a fixed limit. A decode must not
//! panic, must stay within its limit, and must give the same bytes or the same
//! refusal when repeated.

#![no_main]

use libfuzzer_sys::fuzz_target;
use thin_rust_deflate::gzip::decompress_with_limit;

const LIMIT: u64 = 1 << 20;

fuzz_target!(|data: &[u8]| {
    let first = decompress_with_limit(data, LIMIT);
    let second = decompress_with_limit(data, LIMIT);
    assert_eq!(first, second, "a decode is deterministic");
    if let Ok(bytes) = first {
        assert!(bytes.len() as u64 <= LIMIT, "output stays within its limit");
    }
});
