// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! SHA-1 (FIPS 180-4), at once and in a stream, for the formats that require
//! it.
//!
//! **SHA-1 is not collision resistant.** Two different messages with the same
//! digest can be made on purpose. Do not use it for signatures, certificates
//! or any identity of data that someone else chooses. It remains fit where an
//! existing format or protocol names it, such as Git object names, `OpenPGP`
//! version 4 key fingerprints and the `SHA1()` function of SPARQL, and for
//! finding accidental damage or repeats among data that no one chooses against
//! you.
//!
//! | Operation | Items |
//! |---|---|
//! | hash one slice | [`Sha1::digest`] |
//! | hash independent messages into caller storage | [`Sha1::digest_many_into`], [`Sha1Backend::digest_many_into`] |
//! | hash a message in parts | [`Sha1::new`], [`Sha1::update`], [`Sha1::finalize`] |
//! | reuse a hasher | [`Sha1::finalize_reset`], [`Sha1::reset`] |
//! | run one named path | [`Sha1Backend`] |
//!
//! ```
//! use thin_rust_sha1::Sha1;
//!
//! let digest = Sha1::digest(b"abc");
//! assert_eq!(digest[..4], [0xa9, 0x99, 0x3e, 0x36]);
//!
//! let mut hasher = Sha1::new();
//! hasher.update(b"a");
//! hasher.update(b"bc");
//! assert_eq!(hasher.finalize(), digest);
//! ```
//!
//! A digest is an array of bytes in the order of the specification. What a
//! caller hashes, and how it separates one kind of message from another, stays
//! with the caller: the crate adds no prefix, length or label.
//!
//! A short batch destination returns [`OutputTooShort`] before the first
//! write. An item that names an execution path answers `None` where that
//! path cannot run. No function panics.
//!
//! # The `std` feature
//!
//! The crate links `core` only and depends on `thin-rust-block` alone. The default feature
//! `std` asks the processor which paths it can run. Without it the paths are
//! those the build target enables. The feature adds no item and changes no
//! result. No environment variable is read.
//!
//! # Cost
//!
//! Nothing allocates. A digest costs one run of the compression function for
//! each 64 bytes of the message and its padding, which is at least 9 bytes.
//! Whole blocks are read where they lie. A hasher copies a partial block into
//! its buffer and holds no more of the message than that.
//!
//! The compression runs on [`Sha1Backend::selected`]: the SHA extensions of
//! x86-64, the SHA1 instructions of 64-bit Arm, and otherwise, WebAssembly
//! included, the portable path.
//!
//! # Secrets
//!
//! The bytes that a hasher buffers are overwritten on drop. The hash state,
//! the digest and the copies the compiler makes are not. No path branches on
//! message bytes or indexes a table with them, but the crate does not promise
//! constant time. SHA-1 alone authenticates nothing.
//!
//! # Unsafe code
//!
//! The private `kernel` module is the only one that may contain unsafe code.
//! It holds the call into the function compiled for a processor feature, made
//! only once the feature is known to be there. The function itself is safe.
//! The portable path is built on every target and contains no unsafe code. A
//! build for WebAssembly, or for any target other than x86-64 and
//! little-endian 64-bit Arm, has none at all.

#![deny(unsafe_code)]
#![no_std]

#[cfg(feature = "std")]
extern crate std;

mod backend;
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

pub use backend::Sha1Backend;
pub use hasher::{OutputTooShort, Sha1};

/// Compiles the examples of the README as documentation tests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeExamples;
