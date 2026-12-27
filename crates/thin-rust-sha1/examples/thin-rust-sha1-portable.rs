// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Hash a message at once and in parts, observe that a path of another
//! processor is refused, and compare the paths this build can run.

#![forbid(unsafe_code)]

use thin_rust_sha1::{Sha1, Sha1Backend};

const LONGEST: usize = 260;

/// SHA-1 of "abc", from the example values of NIST.
const ABC: [u8; 20] = [
    0xa9, 0x99, 0x3e, 0x36, 0x47, 0x06, 0x81, 0x6a, 0xba, 0x3e, 0x25, 0x71, 0x78, 0x50, 0xc2, 0x6c,
    0x9c, 0xd0, 0xd8, 0x9d,
];

/// Every path gives what the portable one gives, up to `LONGEST` bytes, at
/// once and in parts.
fn paths_agree() {
    let mut message = [0; LONGEST];
    for (byte, value) in message.iter_mut().zip((0..=u8::MAX).cycle()) {
        *byte = value;
    }
    for len in 0..=LONGEST {
        let data = &message[..len];
        let portable = Sha1::digest_with_backend(Sha1Backend::Portable, data);
        assert!(portable.is_some());
        for path in Sha1Backend::all_available() {
            assert_eq!(Sha1::digest_with_backend(path, data), portable);
        }
        let mut hasher = Sha1::new();
        for part in data.chunks(1 + len % 70) {
            hasher.update(part);
        }
        assert_eq!(Some(hasher.finalize_reset()), portable);
    }
}

fn main() {
    assert_eq!(Sha1::digest(b"abc"), ABC);
    let mut digests = [[0; Sha1::OUTPUT_LEN]; 2];
    assert_eq!(Sha1::digest_many_into(&[b"", b"abc"], &mut digests), Ok(()));
    assert_eq!(digests, [Sha1::digest(b""), ABC]);
    paths_agree();

    // No build runs the instructions of both processor families.
    assert!(
        Sha1::with_backend(Sha1Backend::X86Sha).is_none()
            || Sha1::with_backend(Sha1Backend::Aarch64Sha1).is_none()
    );
    if cfg!(target_family = "wasm") {
        assert!(Sha1Backend::all_available().eq([Sha1Backend::Portable]));
        assert_eq!(Sha1::digest_with_backend(Sha1Backend::X86Sha, b"abc"), None);
    }
}
