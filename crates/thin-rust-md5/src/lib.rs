// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! MD5 (RFC 1321), at once and in a stream, for the formats that require it.
//!
//! **MD5 is broken for security.** Anyone can make two different messages with
//! the same digest in seconds on an ordinary computer. Do not use it for
//! signatures, certificates, passwords, message authentication or any identity
//! of data that someone else chooses. It remains fit where an existing format
//! or protocol names it, such as the `MD5()` function of SPARQL, and for
//! finding accidental damage or repeats among data that no one chooses against
//! you.
//!
//! | Operation | Items |
//! |---|---|
//! | hash one slice | [`Md5::digest`] |
//! | hash an iterator of borrowed slices as one message | [`Md5::digest_parts`] |
//! | hash a message in parts | [`Md5::new`], [`Md5::update`], [`Md5::finalize`] |
//! | reuse a hasher | [`Md5::finalize_reset`], [`Md5::reset`] |
//!
//! ```
//! use thin_rust_md5::Md5;
//!
//! let digest = Md5::digest(b"abc");
//! assert_eq!(digest[..4], [0x90, 0x01, 0x50, 0x98]);
//!
//! let mut hasher = Md5::new();
//! hasher.update(b"a");
//! hasher.update(b"bc");
//! assert_eq!(hasher.finalize(), digest);
//! ```
//!
//! A digest is an array of bytes in the order of the specification. What a
//! caller hashes, and how it separates one kind of message from another, stays
//! with the caller: the crate adds no prefix, length or label.
//!
//! Hashing cannot fail. A panic in a caller's iterator propagates.
//!
//! # Targets
//!
//! The crate links `core` only, depends on `thin-rust-block` alone and has no
//! feature and no unsafe code. Every target runs the same code, WebAssembly
//! included: each of the 64 steps of a block needs the result of the one
//! before. No environment variable is read.
//!
//! # Cost
//!
//! Nothing allocates. A digest costs one run of the compression function for
//! each 64 bytes of the message and its padding, which is at least 9 bytes.
//! Whole blocks are read where they lie. A hasher copies a partial block into
//! its buffer and holds no more of the message than that.
//!
//! # Secrets
//!
//! The bytes that a hasher buffers are overwritten on drop. The hash state,
//! the digest and the copies the compiler makes are not. No operation branches
//! on message bytes or indexes a table with them, but the crate does not
//! promise constant time. MD5 alone authenticates nothing.

#![forbid(unsafe_code)]
#![no_std]

#[cfg(test)]
extern crate std;

mod compress;
mod hasher;

pub use hasher::Md5;

/// Compiles the examples of the README as documentation tests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeExamples;
