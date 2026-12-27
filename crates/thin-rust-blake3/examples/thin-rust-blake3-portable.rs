// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Hash a message at once, in parts, under a key and in a batch, read a long
//! output, observe a message that a batch refuses, and compare the paths this
//! build can run.

#![forbid(unsafe_code)]

use thin_rust_blake3::{
    BatchError, Blake3Backend, DeriveKeyContext, Hash, Hasher, MAX_BATCH_MESSAGE, RecordHasher,
    derive_key, hash, hash_batch, keyed_hash, left_subtree_len, merge_subtrees_root,
    subtree_chaining_value,
};

const LONGEST: usize = 70_000;

/// The digest of the empty message, the first official test vector.
const EMPTY: [u8; 32] = [
    0xaf, 0x13, 0x49, 0xb9, 0xf5, 0xf9, 0xa1, 0xa6, 0xa0, 0x40, 0x4d, 0xea, 0x36, 0xdc, 0xc9, 0x49,
    0x9b, 0xcb, 0x25, 0xc9, 0xad, 0xc1, 0x12, 0xb7, 0xcc, 0x9a, 0x93, 0xca, 0xe4, 0x1f, 0x32, 0x62,
];

/// Every path gives what the portable one gives around the ends of blocks,
/// chunks and lanes, at once, in parts and as output.
fn paths_agree(message: &[u8]) {
    for len in [
        0, 1, 63, 64, 65, 128, 1023, 1024, 1025, 2048, 2049, 3072, 4096, 4097, 5120, 8192, 8193,
        16_384, 16_385, 65_536, LONGEST,
    ] {
        let data = &message[..len];
        let digest = hash(data);
        let mut expected = [0; 1000];
        thin_rust_blake3::hash_xof(data, &mut expected);
        assert_eq!(expected[..32], *digest.as_bytes());
        for path in Blake3Backend::all_available() {
            assert_eq!(path.hash(data), Some(digest));
            let Some(mut hasher) = path.streaming::<1024>() else {
                unreachable!("the path is available")
            };
            for part in data.chunks(777) {
                hasher.update(part);
            }
            let mut out = [0; 1000];
            hasher.finalize_xof().fill(&mut out);
            assert_eq!(out, expected);
            let mut reader = hasher.finalize_xof().buffered();
            reader.set_position(63);
            out.fill(0);
            reader.fill(&mut out[63..65]);
            reader.fill(&mut out[65..]);
            assert_eq!(out[63..], expected[63..]);
        }
    }
}

fn batches_agree(message: &[u8]) {
    let inputs: [&[u8]; 20] = core::array::from_fn(|at| &message[at..][..at * 215]);
    for path in Blake3Backend::all_available() {
        let mut out = [Hash::ZERO; 20];
        assert_eq!(path.hash_batch(&inputs, &mut out), Some(Ok(())));
        for (digest, input) in out.iter().zip(inputs) {
            assert_eq!(*digest, hash(input));
        }
    }
    let long = &message[..=MAX_BATCH_MESSAGE];
    let mut out = [Hash::ZERO; 2];
    assert_eq!(
        hash_batch(&[b"abc", long], &mut out),
        Err(BatchError::MessageLength {
            index: 1,
            bytes: long.len()
        })
    );
    assert_eq!(out, [Hash::ZERO; 2]);
}

fn main() {
    assert_eq!(*hash(b"").as_bytes(), EMPTY);
    let mut message = vec![0; LONGEST];
    for (byte, value) in message.iter_mut().zip((0..=250).cycle()) {
        *byte = value;
    }
    paths_agree(&message);
    batches_agree(&message);

    let key = derive_key("thin-rust-blake3 2026-01-01 example", b"material");
    let context = DeriveKeyContext::new("thin-rust-blake3 2026-01-01 example");
    assert_eq!(context.derive(b"material"), key);
    let mut stream: Hasher = context.streaming();
    assert_eq!(
        *stream.update(b"mat").update(b"erial").finalize().as_bytes(),
        key
    );
    let mut hasher = RecordHasher::new_keyed(&key);
    hasher.update(b"a").update(b"bc");
    assert_eq!(hasher.finalize(), keyed_hash(&key, b"abc"));

    // The tree of a message in two pieces.
    let middle = left_subtree_len(5000);
    let (left, right) = message[..5000].split_at(4096);
    let digest = merge_subtrees_root(
        &subtree_chaining_value(left, 0),
        &subtree_chaining_value(right, middle),
    );
    assert_eq!(digest, Hasher::new().update(&message[..5000]).finalize());

    if cfg!(target_family = "wasm") {
        let simd = cfg!(target_feature = "simd128").then_some(Blake3Backend::Wasm32Simd128);
        assert!(
            Blake3Backend::all_available().eq(simd.into_iter().chain([Blake3Backend::Portable]))
        );
    }
}
