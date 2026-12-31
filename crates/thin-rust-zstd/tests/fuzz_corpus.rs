// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The deterministic corpus of the fuzz target, run by the ordinary gate. A
//! frame cut short or altered is refused or decoded within its limit, and a
//! decode never panics.

#![forbid(unsafe_code)]

use thin_rust_zstd::{DecodeLimits, EncoderOptions, compress, decompress};

const LIMITS: DecodeLimits = DecodeLimits {
    window: 1 << 20,
    output: 1 << 20,
};

/// Inputs that cover an empty frame, a literal run, a long repeat and a
/// pseudo-random block.
fn inputs() -> Vec<Vec<u8>> {
    let mut state = 0x2545_f491_4f6c_dd1d_u64;
    let noise = (0..4096)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state.to_le_bytes()[0]
        })
        .collect();
    vec![
        Vec::new(),
        b"a short literal run".to_vec(),
        b"abcabcabc".repeat(400),
        noise,
    ]
}

#[test]
fn a_frame_round_trips_and_a_cut_short_frame_is_refused_at_every_byte() {
    for data in inputs() {
        let frame = compress(&data, EncoderOptions::default()).unwrap();
        assert_eq!(decompress(&frame, LIMITS).unwrap(), data);
        for cut in 0..frame.len() {
            let first = decompress(&frame[..cut], LIMITS);
            assert_eq!(first, decompress(&frame[..cut], LIMITS), "cut {cut}");
            assert!(
                first.is_err(),
                "a frame of {} bytes cut at {cut} decoded",
                frame.len()
            );
        }
    }
}

#[test]
fn an_altered_frame_never_panics_and_stays_within_its_output_limit() {
    for data in inputs() {
        let frame = compress(&data, EncoderOptions::default()).unwrap();
        for at in 0..frame.len() {
            for bit in 0..8 {
                let mut altered = frame.clone();
                altered[at] ^= 1 << bit;
                let first = decompress(&altered, LIMITS);
                assert_eq!(first, decompress(&altered, LIMITS), "byte {at} bit {bit}");
                if let Ok(bytes) = first {
                    assert!(bytes.len() as u64 <= LIMITS.output);
                }
            }
        }
    }
}
