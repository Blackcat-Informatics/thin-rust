// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The deterministic corpus of the fuzz target, run by the ordinary gate.

#![forbid(unsafe_code)]

pub mod fuzz_check;

use fuzz_check::check;
use thin_rust_deflate::{Level, deflate, gzip, zlib};

/// Checks the input, each of its prefixes and each change of one bit.
fn vary(input: &[u8]) {
    for end in 0..=input.len() {
        check(&input[..end]);
    }
    let mut altered = input.to_vec();
    for at in 0..input.len() {
        for bit in 0..8 {
            altered[at] ^= 1 << bit;
            check(&altered);
            altered[at] ^= 1 << bit;
        }
    }
}

#[test]
fn streams_their_prefixes_and_their_changes_are_read_or_refused() {
    let stored = Level::new(0).unwrap_or_default();
    for (data, level) in [
        (b"".to_vec(), Level::default()),
        (b"stored bytes".to_vec(), stored),
        (b"abcabcabcabd".repeat(6), Level::default()),
    ] {
        vary(&deflate::compress(&data, level));
        check(&[deflate::compress(&data, level), b"more".to_vec()].concat());
        vary(&zlib::compress(&data, level));
        vary(&gzip::compress(&data, level));
    }
    let members = [
        gzip::compress(b"one", Level::default()),
        gzip::compress(b"two", stored),
    ];
    vary(&members.concat());
}

#[test]
fn output_is_given_up_to_its_limit() {
    for length in [1 << 18, (1 << 18) + 1] {
        let data = vec![7; length];
        check(&deflate::compress(&data, Level::default()));
        check(&gzip::compress(&data, Level::default()));
    }
}
