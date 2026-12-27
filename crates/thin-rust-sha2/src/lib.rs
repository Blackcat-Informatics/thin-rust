// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! SHA-224, SHA-256, SHA-384 and SHA-512 (FIPS 180-4), at once, in a stream
//! and in batches.
//!
//! | Operation | Items |
//! |---|---|
//! | hash one slice | [`Sha224::digest`], [`Sha256::digest`], [`Sha384::digest`], [`Sha512::digest`] |
//! | hash a message in parts | `new`, `update` and `finalize` of the same types |
//! | choose the width at run time | [`Digest`], [`MAX_OUTPUT_LEN`] |
//! | hash independent slices in order | [`Sha256::digest_many`] |
//! | hash short multipart messages together | [`Sha256Batch`] |
//! | run one named path | [`Sha256Backend`], [`Sha512Backend`], [`Sha256BatchBackend`] |
//!
//! ```
//! use thin_rust_sha2::Sha256;
//!
//! let digest = Sha256::digest(b"abc");
//! assert_eq!(digest[..4], [0xba, 0x78, 0x16, 0xbf]);
//!
//! let mut hasher = Sha256::new();
//! hasher.update(b"a");
//! hasher.update(b"bc");
//! assert_eq!(hasher.finalize(), digest);
//! ```
//!
//! A digest is an array of bytes in the order of the specification. What a
//! caller hashes, and how it separates one kind of message from another, stays
//! with the caller: the crate adds no prefix, length or label.
//!
//! A multipart batch refuses a message it cannot take with [`PushError`].
//! A named execution path returns `None` where that path cannot run.
//! [`Digest::try_finalize_reset`] and [`Sha256::digest_many`] report
//! [`OutputTooShort`] without writing. [`Digest::finalize_reset`] panics
//! on a short output.
//!
//! # The `std` feature
//!
//! The crate links `core` only and depends on `thin-rust-block` alone. The
//! default feature `std` asks the processor which paths it can run. Without it
//! the paths are those the build target enables. The feature adds no item and
//! changes no result. No environment variable is read.
//!
//! # Cost
//!
//! Nothing allocates. A digest costs one run of the compression function for
//! each 64 bytes (SHA-224 and SHA-256) or 128 bytes (SHA-384 and SHA-512) of
//! the message and its padding, which is at least 9 or 17 bytes. Whole blocks
//! are read where they lie. A hasher copies a partial block into its buffer
//! and holds no more of the message than that.
//!
//! The compression runs on [`Sha256Backend::selected`] or
//! [`Sha512Backend::selected`]:
//!
//! * SHA-224 and SHA-256 use the SHA extensions of x86-64 or the SHA2
//!   instructions of 64-bit Arm;
//! * SHA-384 and SHA-512 use an AVX-512 message schedule on x86-64 or the
//!   SHA512 instructions of 64-bit Arm;
//! * everything else, WebAssembly included, runs the portable path.
//!
//! [`Sha256Batch`] hashes up to sixteen messages in the lanes of AVX-512
//! vectors.
//!
//! # Secrets
//!
//! The bytes that a hasher or a batch buffers are overwritten on drop. The hash
//! state, the digest and the copies the compiler makes are not. No path
//! branches on message bytes or indexes a table with them, but the crate does
//! not promise constant time. SHA-2 alone authenticates nothing: a digest of a
//! secret followed by a message can be extended, so use HMAC for that.
//!
//! # Unsafe code
//!
//! The private `kernel` module is the only one that may contain unsafe code.
//! It holds the calls into the functions compiled for a processor feature,
//! each made only once the feature is known to be there. The functions
//! themselves are safe. The portable path is built on every target and
//! contains no unsafe code. A build for WebAssembly, or for any target other
//! than x86-64 and little-endian 64-bit Arm, has none at all.

#![deny(unsafe_code)]
#![no_std]

#[cfg(any(feature = "std", test))]
extern crate std;

mod backend;
mod batch;
mod digest;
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
mod portable;

pub use backend::{Sha256Backend, Sha256BatchBackend, Sha512Backend};
pub use batch::{PushError, Sha256Batch};
pub use digest::{Digest, MAX_OUTPUT_LEN, OutputTooShort};
pub use hasher::{Sha224, Sha256, Sha384, Sha512};

/// Compiles the examples of the README as documentation tests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeExamples;
