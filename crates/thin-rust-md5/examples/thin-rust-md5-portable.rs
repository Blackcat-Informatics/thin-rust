// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Hash a message at once and in parts, and use one hasher for one message
//! after another.

#![forbid(unsafe_code)]

use thin_rust_md5::Md5;

const LONGEST: usize = 260;

/// The digest of "abc" from the test suite of RFC 1321.
const ABC: [u8; 16] = [
    0x90, 0x01, 0x50, 0x98, 0x3c, 0xd2, 0x4f, 0xb0, 0xd6, 0x96, 0x3f, 0x7d, 0x28, 0xe1, 0x7f, 0x72,
];

fn main() {
    assert_eq!(Md5::digest(b"abc"), ABC);
    assert_eq!(Md5::digest_parts([b"a".as_slice(), b"", b"bc"]), ABC);

    let mut message = [0; LONGEST];
    for (byte, value) in message.iter_mut().zip((0..=u8::MAX).cycle()) {
        *byte = value;
    }
    let mut hasher = Md5::new();
    for len in 0..=LONGEST {
        let data = &message[..len];
        for part in data.chunks(1 + len % 70) {
            hasher.update(part);
        }
        assert_eq!(hasher.finalize_reset(), Md5::digest(data));
    }

    // What a reset discards leaves no trace in the next digest.
    hasher.update(&message);
    hasher.reset();
    hasher.update(b"abc");
    assert_eq!(hasher.finalize(), ABC);
}
