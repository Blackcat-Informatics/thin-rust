// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! BLAKE3: hashing, keyed hashing, key derivation and output of any length, at
//! once, in a stream, in batches and over the caller's workers.
//!
//! | Operation | Items |
//! |---|---|
//! | hash one slice | [`hash`], [`keyed_hash`], [`derive_key`] |
//! | write output of any length | [`hash_xof`], [`keyed_hash_xof`], [`derive_key_xof`], [`OutputReader`] |
//! | read output in small pieces | [`OutputReader::buffered`], [`BufferedOutputReader`] |
//! | hash a message in parts | [`Hasher`], [`RecordHasher`], [`Streaming`] |
//! | hash many short messages together | [`hash_batch`], [`keyed_hash_batch`], [`DeriveKeyContext::derive_batch`] |
//! | derive many keys in one context | [`DeriveKeyContext`], [`DeriveKeyContext::streaming`] |
//! | hash one message on several workers | [`hash_with_join`], [`Join`] |
//! | keep and join the nodes of the tree | [`subtree_chaining_value`], [`left_subtree_len`], [`merge_subtrees_non_root`], [`merge_subtrees_root`] |
//! | run one named path | [`Blake3Backend`] |
//!
//! ```
//! use thin_rust_blake3::{Hasher, hash};
//!
//! let digest = hash(b"abc");
//! assert_eq!(digest.as_bytes()[..4], [0x64, 0x37, 0xb3, 0xac]);
//!
//! let mut hasher = Hasher::new();
//! hasher.update(b"a").update(b"bc");
//! assert_eq!(hasher.finalize(), digest);
//! ```
//!
//! What a caller hashes, and how it separates one kind of message from another,
//! stays with the caller: the crate adds no prefix, length or label. The key
//! and the derivation context are the separations that BLAKE3 itself has.
//!
//! # Refusals
//!
//! Hashing cannot fail. A batch answers a message it cannot take with a
//! [`BatchError`]. [`Streaming::try_update`] answers with an [`UpdateError`],
//! and an item that names an execution path with `None` where that path cannot
//! run. A panic marks a mistake of the caller: a message or an output of 2^64
//! bytes or more, or a subtree where no message has one. Both errors implement
//! [`StructuredError`](thin_rust_error::StructuredError).
//!
//! # The `std` feature
//!
//! The crate links `core` only without its default feature. `std` asks the
//! processor which paths it can run, and implements [`std::io::Write`] for the
//! hashers and [`std::io::Read`] for the output. Without it the paths are those
//! the build target enables. The feature changes no result. No environment
//! variable is read.
//!
//! # Cost
//!
//! Nothing allocates and no thread starts. A message costs one compression for
//! each 64 bytes, and one for every two chunks of 1,024 bytes that the tree
//! joins. [`Blake3Backend::selected`] runs the compressions of several chunks
//! side by side where that is faster than one after the other. The length from
//! which it does depends on the path and is in [where the lanes start]. Whole
//! subtrees are read where they lie. A hasher holds its buffer and 54 chaining
//! values inline.
//!
//! [where the lanes start]: https://github.com/Blackcat-Informatics/thin-rust/blob/main/crates/thin-rust-blake3/OPTIMIZATIONS.md#where-the-lanes-start
//!
//! A message on several workers goes through [`hash_with_join`]. The caller
//! implements [`Join`] with its own workers. A caller that schedules the pieces
//! itself hashes subtrees and joins their chaining values.
//!
//! # Secrets
//!
//! Under a key, or with key material, dropping a hasher, a [`DeriveKeyContext`]
//! or either output reader overwrites the key, buffered message bytes and
//! chaining values it holds. The buffered reader also overwrites saved output
//! on replacement and drop. The one-shot functions overwrite the key they hold
//! in words. The state of an unkeyed hash is not overwritten, so its message
//! must not be a secret that has to leave memory. Digests, returned output,
//! the caller's own key and message, chaining values and blocks on a running
//! function's stack, and copies the compiler makes are never overwritten. The overwrite
//! is best effort: Rust does not promise that a compiler keeps the stores.
//!
//! No path branches on message or key bytes or indexes a table with them, but
//! the crate does not promise constant time. `==` on a [`Hash`] may stop at the
//! first difference.
//!
//! # Unsafe code
//!
//! The private `kernel` module is the only one that may contain unsafe code.
//! It holds the calls into the functions compiled for a processor feature,
//! each made only once the feature is known to be there, the load of a 512-bit
//! vector, and the rotation instruction of x86-64. The functions themselves are
//! safe. The portable path is built on every target and contains no unsafe code.
//! A build for WebAssembly, or for any target other than x86-64 and
//! little-endian 64-bit Arm, has none at all.

#![deny(unsafe_code)]
#![no_std]

#[cfg(any(feature = "std", test))]
extern crate std;

mod backend;
mod batch;
mod hasher;
#[cfg_attr(
    any(
        target_arch = "x86_64",
        all(target_arch = "aarch64", target_endian = "little")
    ),
    expect(
        unsafe_code,
        reason = "the optimal form beside a safe base path: each block carries its proof"
    )
)]
mod kernel;
#[cfg(any(
    target_arch = "x86_64",
    all(target_arch = "aarch64", target_endian = "little"),
    all(target_arch = "wasm32", target_feature = "simd128")
))]
mod lanes;
#[cfg(all(target_arch = "aarch64", target_endian = "little"))]
mod neon;
mod output;
mod portable;
mod secret;
#[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
mod simd128;
mod subtree;
mod tree;
#[cfg(target_arch = "x86_64")]
mod x86;

pub use backend::Blake3Backend;
pub use batch::{BatchError, DeriveKeyContext, MAX_BATCH_MESSAGE, hash_batch, keyed_hash_batch};
pub use hasher::{Hasher, RecordHasher, Streaming, UpdateError};
pub use output::{BufferedOutputReader, OutputReader};
pub use subtree::{
    ChainingValue, Join, hash_with_join, left_subtree_len, merge_subtrees_non_root,
    merge_subtrees_root, subtree_chaining_value,
};
pub use tree::{Hash, derive_key, derive_key_xof, hash, hash_xof, keyed_hash, keyed_hash_xof};

/// Compiles the examples of the README as documentation tests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeExamples;
