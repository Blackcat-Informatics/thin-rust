// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Hash a message at once, in parts and in a batch, observe a message that a
//! batch refuses, and compare the paths this build can run.

#![forbid(unsafe_code)]

use thin_rust_sha2::{
    Digest, MAX_OUTPUT_LEN, PushError, Sha224, Sha256, Sha256Backend, Sha256Batch,
    Sha256BatchBackend, Sha384, Sha512, Sha512Backend,
};

const LONGEST: usize = 260;

/// SHA-256 of "abc", from the example values of NIST.
const ABC: [u8; 32] = [
    0xba, 0x78, 0x16, 0xbf, 0x8f, 0x01, 0xcf, 0xea, 0x41, 0x41, 0x40, 0xde, 0x5d, 0xae, 0x22, 0x23,
    0xb0, 0x03, 0x61, 0xa3, 0x96, 0x17, 0x7a, 0x9c, 0xb4, 0x10, 0xff, 0x61, 0xf2, 0x00, 0x15, 0xad,
];

/// The digest through the streaming interface, in parts of `size` bytes.
fn streamed(hasher: &mut dyn Digest, message: &[u8], size: usize) -> [u8; MAX_OUTPUT_LEN] {
    for part in message.chunks(size) {
        hasher.update(part);
    }
    let mut out = [0; MAX_OUTPUT_LEN];
    assert_eq!(hasher.finalize_reset(&mut out), hasher.output_len());
    out
}

/// Every path gives what the portable one gives, up to `LONGEST` bytes, at
/// once and in parts.
fn paths_agree() {
    let mut message = [0; LONGEST];
    for (byte, value) in message.iter_mut().zip((0..=u8::MAX).cycle()) {
        *byte = value;
    }
    for len in 0..=LONGEST {
        let data = &message[..len];
        for path in Sha256Backend::all_available() {
            let portable = Sha256::digest_with_backend(Sha256Backend::Portable, data);
            assert!(portable.is_some());
            assert_eq!(Sha256::digest_with_backend(path, data), portable);
        }
        for path in Sha512Backend::all_available() {
            let portable = Sha512::digest_with_backend(Sha512Backend::Portable, data);
            assert!(portable.is_some());
            assert_eq!(Sha512::digest_with_backend(path, data), portable);
        }
        let size = 1 + len % 70;
        assert_eq!(
            streamed(&mut Sha224::new(), data, size)[..28],
            Sha224::digest(data)
        );
        assert_eq!(
            streamed(&mut Sha256::new(), data, size)[..32],
            Sha256::digest(data)
        );
        assert_eq!(
            streamed(&mut Sha384::new(), data, size)[..48],
            Sha384::digest(data)
        );
        assert_eq!(
            streamed(&mut Sha512::new(), data, size),
            Sha512::digest(data)
        );
    }
}

fn main() {
    assert_eq!(Sha256::digest(b"abc"), ABC);
    let mut hasher = Sha256::new();
    hasher.update(b"abc");
    assert!(hasher.try_finalize_reset(&mut [0; 31]).is_err());
    assert_eq!(hasher.finalize_reset_array(), ABC);
    let mut slots = [[0; 32]; 1];
    assert!(Sha256::digest_many(&[b"abc", b""], &mut slots).is_err());
    assert_eq!(Sha256::digest_many(&[b"abc"], &mut slots), Ok(1));
    assert_eq!(slots[0], ABC);
    paths_agree();

    let mut batch = Sha256Batch::new();
    for path in Sha256BatchBackend::all_available() {
        assert_eq!(batch.push([b"a".as_slice(), b"bc"]), Ok(()));
        let limit = Sha256Batch::MAX_INPUT_LEN;
        assert_eq!(
            batch.push([[0; Sha256Batch::MAX_INPUT_LEN + 1].as_slice()]),
            Err(PushError::TooLong { limit })
        );
        assert_eq!(batch.push([[7; 200].as_slice()]), Ok(()));
        let Some((digests, 2)) = batch.finish_reset_with_backend(path) else {
            unreachable!("the path is available and holds two messages")
        };
        assert_eq!(digests[..2], [ABC, Sha256::digest(&[7; 200])]);
    }

    if cfg!(target_family = "wasm") {
        assert!(Sha256Backend::all_available().eq([Sha256Backend::Portable]));
        assert!(Sha512Backend::all_available().eq([Sha512Backend::Portable]));
        assert!(!Sha256Batch::is_parallel());
    }
}
