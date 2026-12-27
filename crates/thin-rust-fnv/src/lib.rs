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
//! last. Nothing allocates. A batch checks its output length. The crate links `core` only, has
//! no dependency and no feature, and reads no environment variable. It
//! contains no unsafe code.

#![forbid(unsafe_code)]
#![no_std]

/// The offset basis for 64 bits, which is the hash of no bytes.
pub const BASIS: u64 = 0xcbf2_9ce4_8422_2325;

/// The FNV prime for 64 bits, `2^40 + 2^8 + 0xb3`.
pub const PRIME: u64 = 0x0000_0100_0000_01b3;

const fn step(state: u64, byte: u8) -> u64 {
    (state ^ byte as u64).wrapping_mul(PRIME)
}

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
        state = step(state, bytes[index]);
        index += 1;
    }
    state
}

/// The FNV-1a hash of `bytes` with 64 bits, which is [`fold`] from [`BASIS`].
#[must_use]
pub const fn fnv1a64(bytes: &[u8]) -> u64 {
    fold(BASIS, bytes)
}

/// Fold borrowed fragments in order, with no separators between them.
/// An empty iterator returns `state`. The iterator supplies any storage.
///
/// # Panics
/// Propagates a panic from the iterator.
#[must_use]
pub fn fold_parts<'a>(state: u64, parts: impl IntoIterator<Item = &'a [u8]>) -> u64 {
    parts.into_iter().fold(state, fold)
}

/// Too few slots to hold the independent hashes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OutputTooShort {
    /// One slot per suffix.
    pub required: usize,
    /// Number of slots supplied.
    pub available: usize,
}

impl core::fmt::Display for OutputTooShort {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(
            f,
            "need {} hash slots, got {}",
            self.required, self.available
        )
    }
}

impl core::error::Error for OutputTooShort {}

/// Fold each suffix independently from `state` into the corresponding output
/// slot. Surplus slots stay unchanged. Use [`BASIS`] for independent names
/// or a previously folded prefix to share its work among suffixes.
///
/// # Errors
/// Returns [`OutputTooShort`] before writing if any suffix lacks a slot.
pub fn fold_many(state: u64, suffixes: &[&[u8]], out: &mut [u64]) -> Result<(), OutputTooShort> {
    if out.len() < suffixes.len() {
        return Err(OutputTooShort {
            required: suffixes.len(),
            available: out.len(),
        });
    }
    let mut remaining = suffixes;
    let mut slots = out;
    while let Some((first, tail)) = remaining.split_first() {
        if let [a, b, c, d, rest @ ..] = remaining
            && a.len() == b.len()
            && a.len() == c.len()
            && a.len() == d.len()
        {
            let mut hashes = [state; 4];
            for i in 0..a.len() {
                hashes[0] = step(hashes[0], a[i]);
                hashes[1] = step(hashes[1], b[i]);
                hashes[2] = step(hashes[2], c[i]);
                hashes[3] = step(hashes[3], d[i]);
            }
            slots[..4].copy_from_slice(&hashes);
            slots = &mut slots[4..];
            remaining = rest;
        } else {
            slots[0] = fold(state, first);
            slots = &mut slots[1..];
            remaining = tail;
        }
    }
    Ok(())
}

/// Compiles the examples of the README as documentation tests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeExamples;
