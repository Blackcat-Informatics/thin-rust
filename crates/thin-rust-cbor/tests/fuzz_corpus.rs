// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The deterministic corpus of the fuzz target, run by the ordinary gate.

#![forbid(unsafe_code)]

pub mod fuzz_check;

use fuzz_check::check;
use thin_rust_cbor::{Options, validate};

/// Checks the input, each of its prefixes and each of its bytes replaced by a head of
/// each major type, with each form of the argument that follows a head.
fn vary(input: &[u8]) {
    for at in 0..input.len() {
        check(&input[..at]);
        for major in 0..8_u8 {
            for argument in [0, 1, 23, 24, 25, 27, 28, 31] {
                let head = [major << 5 | argument];
                check(&[&input[..at], &head, &input[at + 1..]].concat());
            }
        }
    }
    check(input);
}

#[test]
fn documents_their_prefixes_and_their_changes_are_read_or_refused() {
    let inputs: [&[u8]; 5] = [
        // {_ "b": 1, "a": [2]}, with an indefinite length and unsorted keys.
        b"\xbf\x61b\x18\x01\x61a\x81\x02\xff",
        // Chunks of text, tags 2 and 3, and floats of three widths.
        b"\x86\x7f\x61a\x62\xc3\xa9\xff\xc2\x42\x01\x00\xc3\x41\x05\xf9\x3c\x00\xfa\x3f\xc0\x00\x00\xfb\x7f\xf8\x00\x00\x00\x00\x00\x01",
        b"\xa2\x01\x02\x01\x03",
        b"\x01\xf6\xe0\xf8\x20",
        b"\x9b\xff\xff\xff\xff\xff\xff\xff\xff",
    ];
    for (place, input) in inputs.into_iter().enumerate() {
        // The first two are documents. The others are refused.
        let verdict = validate(input, Options::default());
        assert_eq!(verdict.is_ok(), place < 2, "{input:x?}: {verdict:?}");
        vary(input);
    }
}

#[test]
fn nesting_and_length_are_read_up_to_their_limits() {
    for depth in [31, 32, 33] {
        check(&[b"\x81".repeat(depth), b"\x00".to_vec()].concat());
    }
    for length in [(1_u32 << 16) - 5, (1 << 16) - 4] {
        let mut input = vec![0x5a];
        input.extend(length.to_be_bytes());
        input.resize(input.len() + length as usize, 7);
        check(&input);
    }
}

#[test]
fn sorted_keys_can_need_more_work_than_the_document() {
    // Each map is the first value of the one around it, and is closed before the other
    // keys of that one. In the deterministic order it follows them, so the keys of all
    // maps are held together.
    for (maps, count) in [(2, 1_730_u16), (5, 2_760)] {
        let mut input = Vec::new();
        for _ in 1..maps {
            input.push(0xb9);
            input.extend((count + 1).to_be_bytes());
            input.extend(b"\x61a");
        }
        input.push(0xb9);
        input.extend(count.to_be_bytes());
        for _ in 0..maps {
            for key in 0..count {
                input.push(0x19);
                input.extend((key + 256).to_be_bytes());
                input.push(0);
            }
        }
        assert_eq!(validate(&input, Options::default()), Ok(()));
        check(&input);
    }
}
