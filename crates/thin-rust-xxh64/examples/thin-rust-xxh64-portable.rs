// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Hash a message at once and as it arrives, and find a changed byte by the
//! checksum behind the message.

#![forbid(unsafe_code)]

use thin_rust_xxh64::{Xxh64, hash, hash_parts};

/// The low four bytes of the hash, as a Zstandard frame stores them.
fn checksum(content: &[u8]) -> [u8; 4] {
    let [a, b, c, d, ..] = hash(0, content).to_le_bytes();
    [a, b, c, d]
}

fn main() {
    // The answers of the reference library.
    assert_eq!(hash(0, b""), 0xef46_db37_51d8_e999);
    assert_eq!(hash(0, b"abc"), 0x44bc_2cf5_ad77_0999);

    let mut content = [0; 200];
    for (byte, value) in content.iter_mut().zip(0..) {
        *byte = value;
    }
    for size in 1..=content.len() {
        let mut state = Xxh64::with_seed(9);
        for part in content.chunks(size) {
            state.update(part);
        }
        let whole = hash(9, &content);
        assert_eq!(state.finish(), whole);
        assert_eq!(hash_parts(9, content.chunks(size)), whole);
    }

    let stored = checksum(&content);
    assert_eq!(checksum(&content), stored);
    content[150] ^= 1;
    assert_ne!(checksum(&content), stored);
}
