// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The hash functions SHA3-224, SHA3-256, SHA3-384 and SHA3-512 and the
//! extendable-output functions `SHAKE128` and `SHAKE256` (FIPS 202).
//!
//! | Operation | Items |
//! |---|---|
//! | hash one slice | [`Sha3_224::digest`](Sha3::digest), and the same of [`Sha3_256`], [`Sha3_384`] and [`Sha3_512`] |
//! | hash a message in parts | `new`, `update` and `finalize` of the same types |
//! | take output of any length | [`Shake128`] and [`Shake256`], with [`Shake::digest`] |
//! | take output in parts | [`Shake::finalize`] and [`ShakeReader::squeeze`] |
//! | reuse storage for independent messages | [`Sha3::finalize_reset`] or [`Shake::finalize_into_reset`] |
//!
//! ```
//! use thin_rust_sha3::Sha3_256;
//!
//! let digest = Sha3_256::digest(b"abc");
//! assert_eq!(digest[..4], [0x3a, 0x98, 0x5d, 0xa7]);
//!
//! let mut hasher = Sha3_256::new();
//! hasher.update(b"a");
//! hasher.update(b"bc");
//! assert_eq!(hasher.finalize(), digest);
//! ```
//!
//! An extendable-output function absorbs the message before giving output.
//! Request a known length directly or turn the sponge into a reader for
//! successive requests. Both give the same bytes.
//!
//! ```
//! use thin_rust_sha3::Shake256;
//!
//! let mut sponge = Shake256::new();
//! sponge.update(b"abc");
//! let mut reader = sponge.finalize();
//! let mut first = [0; 17];
//! let mut next = [0; 200];
//! reader.squeeze(&mut first);
//! reader.squeeze(&mut next);
//!
//! let mut whole = [0; 217];
//! Shake256::digest(b"abc", &mut whole);
//! assert_eq!(first, whole[..17]);
//! assert_eq!(next, whole[17..]);
//! ```
//!
//! A reader takes no more input:
//!
//! ```compile_fail
//! let mut reader = thin_rust_sha3::Shake128::new().finalize();
//! reader.update(b"more input");
//! ```
//!
//! A message is a whole number of bytes. What a caller hashes, and how it
//! separates one kind of message from another, stays with the caller: the
//! crate adds no prefix, length or label beyond the padding of the
//! specification. No operation can fail.
//!
//! # Targets
//!
//! The crate links `core` only, depends on `thin-rust-block` alone and has no
//! feature. Every target runs the same code, WebAssembly included. No environment variable is
//! read.
//!
//! # Cost
//!
//! Nothing allocates. The unit of work is one run of the permutation
//! Keccak-f\[1600\]. A rate is the number of bytes that one run takes in or
//! gives out: 144, 136, 104 and 72 bytes for SHA3-224, SHA3-256, SHA3-384 and
//! SHA3-512, 168 bytes for `SHAKE128` and 136 bytes for `SHAKE256`. A message
//! of `n` bytes costs `n / rate + 1` runs, rounded down. A SHA-3 digest costs
//! no further run. An output of `m > 0` bytes costs `(m - 1) / rate` further
//! runs, rounded down. Each absorbing state holds 200 bytes of lanes.
//! The incomplete block takes 144 bytes for SHA-3 and 168 for SHAKE.
//!
//! # Secrets
//!
//! Hashers, sponges and readers overwrite their state on drop. Both forms
//! of finalization overwrite the absorbing state and incomplete block.
//! Each run of the permutation overwrites its workspace. The overwrite is that of
//! `thin_rust_block::SecretArray`: the array goes through `black_box` and a
//! compiler fence follows, and `black_box` is best effort that does not bind
//! the compiler. Copies that the compiler makes in registers or on the stack,
//! among them those that a move of a value can leave behind, are out of reach,
//! and a digest or an output is the caller's to erase. No operation branches
//! on message bytes or indexes a table with them, but the crate does not
//! promise constant time.

#![forbid(unsafe_code)]
#![no_std]

mod keccak;
mod sha3;
mod shake;
mod sponge;

pub use sha3::{Sha3, Sha3_224, Sha3_256, Sha3_384, Sha3_512};
pub use shake::{Shake, Shake128, Shake256, ShakeReader};

/// Compiles the examples of the README as documentation tests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeExamples;
