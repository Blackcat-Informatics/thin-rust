// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! No operation of the crate allocates.

#![forbid(unsafe_code)]

use std::hint::black_box;

use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow, Measurement};
use thin_rust_blake3::{
    Blake3Backend, DeriveKeyContext, Hash, Hasher, Join, RecordHasher, Streaming, derive_key,
    derive_key_xof, hash, hash_batch, hash_with_join, hash_xof, keyed_hash, keyed_hash_batch,
    keyed_hash_xof, left_subtree_len, merge_subtrees_non_root, merge_subtrees_root,
    subtree_chaining_value,
};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

const KEY: [u8; 32] = [7; 32];
const CONTEXT: &str = "thin-rust-blake3 2026-01-01 allocation tests";

/// The empty message, a chunk, a few chunks and more than one path takes at
/// once.
const LENGTHS: [usize; 5] = [0, 1024, 5000, 70_000, 600_000];

fn assert_free(work: impl FnOnce(), what: &str) {
    let window = CurrentThreadWindow::open();
    work();
    let used = window.close();
    assert_eq!(used, Measurement::default(), "{what}");
}

struct InTurn;

impl Join for InTurn {
    fn join<A: Send, B: Send>(
        &self,
        left: impl FnOnce() -> A + Send,
        right: impl FnOnce() -> B + Send,
    ) -> (A, B) {
        (left(), right())
    }
}

#[test]
fn one_shot_functions_and_trees_allocate_nothing() {
    let data = vec![0xab; 600_000];
    let mut out = [0; 3000];
    for len in LENGTHS {
        assert_free(
            || {
                let data = black_box(&data[..len]);
                let digest = hash(data);
                for path in Blake3Backend::all_available() {
                    assert_eq!(path.hash(data), Some(digest));
                }
                assert_eq!(hash_with_join(data, 4096, &InTurn), digest);
                hash_xof(data, &mut out);
                assert_eq!(out[..32], *digest.as_bytes());
                keyed_hash_xof(&KEY, data, &mut out);
                assert_eq!(out[..32], *keyed_hash(&KEY, data).as_bytes());
                derive_key_xof(CONTEXT, data, &mut out);
                assert_eq!(out[..32], derive_key(CONTEXT, data));
                let context = DeriveKeyContext::new(CONTEXT);
                assert_eq!(out[..32], context.derive(data));
                if len > 1024 {
                    let middle = left_subtree_len(len as u64);
                    let (left, right) = data.split_at(usize::try_from(middle).unwrap_or(0));
                    let left_value = subtree_chaining_value(left, 0);
                    let right_value = subtree_chaining_value(right, middle);
                    assert_eq!(merge_subtrees_root(&left_value, &right_value), digest);
                    black_box(merge_subtrees_non_root(&left_value, &right_value));
                    let (left, right) = (
                        context.subtree_chaining_value(left, 0).unwrap_or_default(),
                        context
                            .subtree_chaining_value(right, middle)
                            .unwrap_or_default(),
                    );
                    black_box(context.merge_subtrees_non_root(&left, &right));
                    assert_eq!(
                        out[..32],
                        *context.merge_subtrees_root(&left, &right).as_bytes()
                    );
                }
            },
            "one call",
        );
    }
}

fn stream<const BUFFER: usize>(data: &[u8]) {
    let selected = [
        Streaming::<BUFFER>::new(),
        Streaming::new_keyed(&KEY),
        Streaming::new_derive_key(CONTEXT),
    ];
    for hasher in selected {
        run(hasher, data);
    }
    for path in Blake3Backend::all_available() {
        let hashers = [
            path.streaming::<BUFFER>(),
            path.keyed_streaming(&KEY),
            path.derive_key_streaming(CONTEXT),
        ];
        for hasher in hashers.into_iter().flatten() {
            run(hasher, data);
        }
    }
}

fn run<const BUFFER: usize>(mut hasher: Streaming<BUFFER>, data: &[u8]) {
    for part in data.chunks(1500) {
        hasher.update(part);
    }
    let digest = hasher.clone().finalize();
    let mut out = [0; 3000];
    let mut reader = hasher.finalize_xof();
    reader.fill(&mut out);
    reader.set_position(1);
    assert_eq!(out[..32], *digest.as_bytes());
    hasher.reset();
    assert!(hasher.try_update(data, |_| Ok::<_, ()>(())).is_ok());
    assert_eq!(hasher.try_finalize(|_| Ok::<_, ()>(())), Ok(digest));
    #[cfg(feature = "std")]
    {
        use std::io::{Read as _, Write as _};
        hasher.reset();
        assert!(hasher.write_all(data).is_ok());
        assert!(hasher.finalize_xof().read_exact(&mut out).is_ok());
    }
}

#[test]
fn hashers_and_readers_allocate_nothing() {
    let data = vec![0xab; 600_000];
    for len in LENGTHS {
        assert_free(
            || {
                stream::<1024>(&data[..len]);
                stream::<16384>(&data[..len]);
            },
            "a stream",
        );
    }
    assert_free(
        || {
            black_box((Hasher::default(), RecordHasher::default()));
        },
        "an empty hasher",
    );
}

#[test]
fn batches_allocate_nothing() {
    let data = [0xab; 4096];
    let inputs: [&[u8]; 20] = core::array::from_fn(|at| &data[..at * 215]);
    let mut out = [Hash::ZERO; 20];
    let context = DeriveKeyContext::new(CONTEXT);
    assert_free(
        || {
            assert_eq!(hash_batch(&inputs, &mut out), Ok(()));
            assert_eq!(keyed_hash_batch(&KEY, &inputs, &mut out), Ok(()));
            assert_eq!(context.derive_batch(&inputs, &mut out), Ok(()));
            assert!(hash_batch(&inputs, &mut out[..3]).is_err());
            for path in Blake3Backend::all_available() {
                assert_eq!(path.hash_batch(&inputs, &mut out), Some(Ok(())));
                assert_eq!(path.keyed_hash_batch(&KEY, &inputs, &mut out), Some(Ok(())));
                assert_eq!(
                    path.derive_key_batch(&context, &inputs, &mut out),
                    Some(Ok(()))
                );
            }
        },
        "a batch",
    );
}
