// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! FNV-1a with 64 bits, the hash of Fowler, Noll and Vo as
//! [RFC 9923](https://www.rfc-editor.org/rfc/rfc9923) describes it.
//!
//! For each byte, the state takes the byte by exclusive or and is multiplied
//! by a prime modulo 2^64. The first state is the offset basis.
//!
//! ```
//! use thin_rust_fnv::{BASIS, fnv1a64, fold};
//!
//! assert_eq!(fnv1a64(b"foobar"), 0x8594_4171_f739_67e8);
//!
//! // In parts, from one state to the next.
//! let state = fold(BASIS, b"foo");
//! assert_eq!(fold(state, b"bar"), fnv1a64(b"foobar"));
//!
//! // At compile time.
//! const NAME: u64 = fnv1a64(b"name");
//! assert_eq!(NAME, fnv1a64(b"name"));
//! ```
//!
//! The state is the whole of a running hash, and it is also the result, so
//! there is no type to hold it. The parts of a sequence leave no mark: `"ab"`
//! and `"c"` give the hash of `"a"` and `"bc"`. A caller that must tell them
//! apart folds a separator or a length between them.
//!
//! FNV-1a suits short keys and stable names. It is not a cryptographic hash.
//! It is easy to make two inputs with the same result.
//!
//! # Cost
//!
//! One exclusive or and one multiplication for each byte, each waiting for the
//! last. Nothing allocates, fails or panics. The crate links `core` only, has
//! no dependency and no feature, and reads no environment variable. It
//! contains no unsafe code.

#![forbid(unsafe_code)]
#![no_std]

/// The offset basis for 64 bits, which is the hash of no bytes.
pub const BASIS: u64 = 0xcbf2_9ce4_8422_2325;

/// The FNV prime for 64 bits, `2^40 + 2^8 + 0xb3`.
pub const PRIME: u64 = 0x0000_0100_0000_01b3;

/// The state after `bytes`, from the state before them.
///
/// Start from [`BASIS`] for the published hash, from an earlier result to go
/// on with it, or from a value of your own for a separate family of hashes.
/// Any state is allowed. From the state zero, zero bytes leave it zero.
///
/// The function allocates nothing and does not panic. The result is the same on
/// every target.
#[must_use]
pub const fn fold(state: u64, bytes: &[u8]) -> u64 {
    let mut state = state;
    // A constant function cannot run a `for` loop.
    let mut index = 0;
    while index < bytes.len() {
        state ^= bytes[index] as u64;
        state = state.wrapping_mul(PRIME);
        index += 1;
    }
    state
}

/// The FNV-1a hash of `bytes` with 64 bits, which is [`fold`] from [`BASIS`].
#[must_use]
pub const fn fnv1a64(bytes: &[u8]) -> u64 {
    fold(BASIS, bytes)
}

/// Compiles the examples of the README as documentation tests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeExamples;
