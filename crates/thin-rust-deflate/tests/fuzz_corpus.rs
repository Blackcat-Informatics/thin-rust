// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The deterministic corpus of the fuzz target, run by the ordinary gate. A gzip
//! member cut short is refused, and an altered member decodes within its limit
//! or is refused; no decode panics.

#![forbid(unsafe_code)]

use thin_rust_deflate::Level;
use thin_rust_deflate::gzip::{compress, decompress_with_limit};

const LIMIT: u64 = 1 << 20;

/// Inputs that cover an empty member, a literal run, a long repeat and a
/// pseudo-random block.
fn inputs() -> Vec<Vec<u8>> {
    let noise = (0_u64..4096)
        .map(|index| (index.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 56) as u8)
        .collect();
    vec![
        Vec::new(),
        b"a short literal run".to_vec(),
        b"abcabcabc".repeat(400),
        noise,
    ]
}

#[test]
fn a_member_round_trips_and_a_cut_short_member_is_refused_at_every_byte() {
    for data in inputs() {
        let bytes = compress(&data, Level::DEFAULT);
        assert_eq!(decompress_with_limit(&bytes, LIMIT).unwrap(), data);
        for cut in 0..bytes.len() {
            let first = decompress_with_limit(&bytes[..cut], LIMIT);
            assert_eq!(
                first,
                decompress_with_limit(&bytes[..cut], LIMIT),
                "cut {cut}"
            );
            assert!(
                first.is_err(),
                "a member of {} bytes cut at {cut} decoded",
                bytes.len()
            );
        }
    }
}

#[test]
fn an_altered_member_never_panics_and_stays_within_its_limit() {
    for data in inputs() {
        let bytes = compress(&data, Level::DEFAULT);
        for at in 0..bytes.len() {
            for bit in 0..8 {
                let mut altered = bytes.clone();
                altered[at] ^= 1 << bit;
                let first = decompress_with_limit(&altered, LIMIT);
                assert_eq!(
                    first,
                    decompress_with_limit(&altered, LIMIT),
                    "byte {at} bit {bit}"
                );
                if let Ok(out) = first {
                    assert!(out.len() as u64 <= LIMIT);
                }
            }
        }
    }
}
