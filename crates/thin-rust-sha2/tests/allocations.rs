// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! No hashing operation allocates.

#![forbid(unsafe_code)]

use std::hint::black_box;

use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow, Measurement};
use thin_rust_sha2::{
    Digest, MAX_OUTPUT_LEN, Sha224, Sha256, Sha256Backend, Sha256Batch, Sha256BatchBackend, Sha384,
    Sha512, Sha512Backend,
};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

/// The empty message, one whose padding needs a further block, and whole
/// blocks with a rest.
const LENGTHS: [usize; 3] = [0, 127, 1000];

fn assert_free(work: impl FnOnce()) {
    let window = CurrentThreadWindow::open();
    work();
    assert_eq!(window.close(), Measurement::default());
}

#[test]
fn one_shot_and_streaming_allocate_nothing_on_any_path() {
    let data = [0xab; 1000];
    macro_rules! width {
        ($hasher:ident, $backend:ident) => {
            for len in LENGTHS {
                assert_free(|| {
                    let data = black_box(&data[..len]);
                    let expected = $hasher::digest(data);
                    for path in $backend::all_available() {
                        assert_eq!($hasher::digest_with_backend(path, data), Some(expected));
                        let Some(mut hasher) = $hasher::with_backend(path) else {
                            unreachable!("the path is available")
                        };
                        for part in data.chunks(300) {
                            hasher.update(part);
                        }
                        let mut out = [0; MAX_OUTPUT_LEN];
                        let written = hasher.clone().finalize_reset(&mut out);
                        assert_eq!(out[..written], expected);
                        assert_eq!(hasher.finalize_reset_array(), expected);
                        hasher.update(b"next");
                        assert_eq!(hasher.finalize(), $hasher::digest(b"next"));
                    }
                });
            }
        };
    }
    width!(Sha224, Sha256Backend);
    width!(Sha256, Sha256Backend);
    width!(Sha384, Sha512Backend);
    width!(Sha512, Sha512Backend);
}

#[test]
fn a_batch_allocates_nothing_on_any_path() {
    assert_free(|| {
        let mut out = [[0; 32]; 17];
        assert_eq!(
            Sha256::digest_many(&[black_box(b"abc".as_slice()); 17], &mut out),
            Ok(17)
        );
        assert_eq!(out, [Sha256::digest(b"abc"); 17]);
        let mut batch = Sha256Batch::new();
        for path in Sha256BatchBackend::all_available() {
            for _ in 0..Sha256Batch::CAPACITY {
                assert!(batch.push([black_box(b"abc".as_slice())]).is_ok());
            }
            assert!(batch.push([black_box(b"abc".as_slice())]).is_err());
            assert!(batch.finish_reset_with_backend(path).is_some());
            assert!(batch.push([black_box(b"abc".as_slice())]).is_ok());
            assert_eq!(batch.finish_reset().0[0], Sha256::digest(b"abc"));
        }
    });
}
