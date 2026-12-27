// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Hash a message at once and in parts, and take output of a chosen length.

#![forbid(unsafe_code)]

use thin_rust_sha3::{Sha3_224, Sha3_256, Sha3_384, Sha3_512, Shake128, Shake256};

/// SHA3-256 of "abc", from the example values of NIST.
const ABC: [u8; 32] = [
    0x3a, 0x98, 0x5d, 0xa7, 0x4f, 0xe2, 0x25, 0xb2, 0x04, 0x5c, 0x17, 0x2d, 0x6b, 0xd3, 0x90, 0xbd,
    0x85, 0x5f, 0x08, 0x6e, 0x3e, 0x9d, 0x52, 0x5b, 0x46, 0xbf, 0xe2, 0x45, 0x11, 0x43, 0x15, 0x32,
];

const LONGEST: usize = 400;

/// One digest of each width in parts of `size` bytes equals the one at once.
fn parts_agree(data: &[u8], size: usize) {
    macro_rules! width {
        ($hasher:ident) => {
            let mut hasher = $hasher::new();
            for part in data.chunks(size) {
                hasher.update(part);
            }
            assert_eq!(hasher.finalize_reset(), $hasher::digest(data));
            assert_eq!(hasher.finalize(), $hasher::digest(&[]));
        };
    }
    width!(Sha3_224);
    width!(Sha3_256);
    width!(Sha3_384);
    width!(Sha3_512);
}

/// The output of a sponge in parts of `size` bytes equals the one at once.
macro_rules! output_agrees {
    ($sponge:ident, $data:expr, $size:expr) => {
        let mut whole = [0; LONGEST];
        $sponge::digest($data, &mut whole);
        let mut sponge = $sponge::new();
        for part in $data.chunks($size) {
            sponge.update(part);
        }
        let mut reader = sponge.clone().finalize();
        let mut parts = [0; LONGEST];
        for part in parts.chunks_mut($size) {
            reader.squeeze(part);
        }
        assert_eq!(parts, whole);
        sponge.finalize_into_reset(&mut parts);
        assert_eq!(parts, whole);
    };
}

fn main() {
    assert_eq!(Sha3_256::digest(b"abc"), ABC);
    let mut message = [0; LONGEST];
    for (byte, value) in message.iter_mut().zip((0..=u8::MAX).cycle()) {
        *byte = value;
    }
    for len in 0..=LONGEST {
        let data = &message[..len];
        let size = 1 + len % 170;
        parts_agree(data, size);
        output_agrees!(Shake128, data, size);
        output_agrees!(Shake256, data, size);
    }
}
