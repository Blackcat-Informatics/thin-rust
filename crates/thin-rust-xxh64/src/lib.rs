// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! `XXH64`, the 64-bit hash that Zstandard frames and Parquet Bloom filters
//! fix by specification, at once and in a stream.
//!
//! | Operation | Item |
//! |---|---|
//! | hash one slice | [`hash`] |
//! | hash an iterator of borrowed parts | [`hash_parts`] |
//! | keep a stream or reuse a prefix | [`Xxh64`] |
//!
//! ```
//! use thin_rust_xxh64::{Xxh64, hash};
//!
//! assert_eq!(hash(0, b""), 0xef46_db37_51d8_e999);
//!
//! let mut state = Xxh64::new();
//! state.update(b"a");
//! state.update(b"bc");
//! assert_eq!(state.finish(), hash(0, b"abc"));
//! ```
//!
//! The result is a pure function of the seed and the bytes, as the
//! [specification](https://github.com/Cyan4973/xxHash/blob/dev/doc/xxhash_spec.md#xxh64-algorithm-description)
//! defines it. It is the same on every target and for every split of the
//! bytes. A format that stores the hash states the order of its eight bytes.
//!
//! `XXH64` is not a cryptographic hash. A result proves nothing about who made
//! the bytes, and the seed is not a key.
//!
//! # Cost
//!
//! Hashing allocates nothing and cannot fail or panic. A caller's iterator
//! may allocate or panic. Whole stripes of 32 bytes are read where they lie.
//! [`Xxh64`] holds 80 bytes and buffers incomplete stripes.
//!
//! The crate links `core` only, has no dependency and no feature, and reads no
//! environment variable. It contains no unsafe code.

#![forbid(unsafe_code)]
#![no_std]

use core::fmt;
use core::hash::Hasher;

/// The bytes that the four accumulators take in one round, eight each.
const STRIPE: usize = 32;

/// The first of the five primes that the specification fixes.
///
/// It is public for a caller that needs an odd multiplier of 64 bits. An
/// encoder may use it to index a match table.
pub const PRIME_1: u64 = 0x9e37_79b1_85eb_ca87;
const PRIME_2: u64 = 0xc2b2_ae3d_27d4_eb4f;
const PRIME_3: u64 = 0x1656_67b1_9e37_79f9;
const PRIME_4: u64 = 0x85eb_ca77_c2b2_ae63;
const PRIME_5: u64 = 0x27d4_eb2f_1656_67c5;

/// The `XXH64` of bytes that arrive in parts.
///
/// However the bytes are split over the calls of [`update`](Self::update),
/// [`finish`](Self::finish) gives [`hash`] of all of them. No method
/// allocates, fails or panics. The length is counted modulo 2^64, as the
/// specification does.
///
/// The type is also a [`Hasher`], for an interface that asks for one. Its
/// `write` is `update`. The integer methods of that trait, such as
/// `write_u32`, pass the bytes in the order of the target, so a result that
/// must be equal on every target comes from bytes alone.
///
/// The state holds up to 32 bytes of the input. They are not overwritten after
/// use, nor when the value is dropped, so they can stay in memory. This hash is
/// not for secrets.
#[derive(Clone)]
pub struct Xxh64 {
    length: u64,
    accumulators: [u64; 4],
    /// Whether the accumulators have taken a stripe. The length does not say
    /// so once it has wrapped.
    striped: bool,
    /// The incomplete stripe, as many bytes as the length has past a multiple
    /// of [`STRIPE`].
    buffer: [u8; STRIPE],
}

impl Xxh64 {
    /// A state with nothing absorbed and the seed zero.
    #[must_use]
    pub const fn new() -> Self {
        Self::with_seed(0)
    }

    /// A state with nothing absorbed and the given seed.
    #[must_use]
    pub const fn with_seed(seed: u64) -> Self {
        Self {
            length: 0,
            accumulators: initial(seed),
            striped: false,
            buffer: [0; STRIPE],
        }
    }

    /// Absorbs the next bytes. An empty slice changes nothing.
    #[inline]
    pub fn update(&mut self, mut input: &[u8]) {
        let filled = self.filled();
        self.length = self.length.wrapping_add(input.len() as u64);
        if filled > 0 {
            let space = &mut self.buffer[filled..];
            let Some((head, rest)) = input.split_at_checked(space.len()) else {
                space[..input.len()].copy_from_slice(input);
                return;
            };
            space.copy_from_slice(head);
            accumulate(&mut self.accumulators, core::slice::from_ref(&self.buffer));
            self.striped = true;
            input = rest;
        }
        let (stripes, rest) = input.as_chunks();
        accumulate(&mut self.accumulators, stripes);
        self.striped |= !stripes.is_empty();
        self.buffer[..rest.len()].copy_from_slice(rest);
    }

    /// The hash of the bytes absorbed so far.
    ///
    /// The state does not change, so more bytes can follow, and each prefix
    /// of a stream can be asked for its hash.
    #[must_use]
    #[inline]
    pub fn finish(&self) -> u64 {
        self.finish_tail(self.length, &self.buffer[..self.filled()])
    }

    #[inline]
    fn finish_tail(&self, length: u64, tail: &[u8]) -> u64 {
        let start = if self.striped {
            converge(&self.accumulators)
        } else {
            // The third accumulator holds the seed until the first stripe.
            self.accumulators[2].wrapping_add(PRIME_5)
        };
        finalize(start, length, tail)
    }

    /// Return the hash as if `last` followed the absorbed bytes. The prefix
    /// stays available for another suffix or for more [`Self::update`] calls.
    /// At most one stripe joins the prefix and suffix in temporary storage.
    #[must_use]
    pub fn finish_with(&self, mut last: &[u8]) -> u64 {
        if last.is_empty() {
            return self.finish();
        }
        let length = self.length.wrapping_add(last.len() as u64);
        let filled = self.filled();
        let mut accumulators = self.accumulators;
        if filled > 0 {
            let mut joined = self.buffer;
            let take = last.len().min(STRIPE - filled);
            joined[filled..filled + take].copy_from_slice(&last[..take]);
            if filled + take < STRIPE {
                return self.finish_tail(length, &joined[..filled + take]);
            }
            accumulate(&mut accumulators, core::slice::from_ref(&joined));
            last = &last[take..];
        } else if last.len() < STRIPE {
            return self.finish_tail(length, last);
        }
        let (stripes, tail) = last.as_chunks();
        accumulate(&mut accumulators, stripes);
        finalize(converge(&accumulators), length, tail)
    }

    /// The length of the incomplete stripe.
    #[inline]
    const fn filled(&self) -> usize {
        // A stripe divides 256, so the lowest byte of the length says it.
        self.length.to_le_bytes()[0] as usize % STRIPE
    }
}

impl Default for Xxh64 {
    fn default() -> Self {
        Self::new()
    }
}

/// Shows the name alone, so that no absorbed byte reaches a log.
impl fmt::Debug for Xxh64 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Xxh64").finish_non_exhaustive()
    }
}

impl Hasher for Xxh64 {
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        self.update(bytes);
    }

    #[inline]
    fn finish(&self) -> u64 {
        Self::finish(self)
    }
}

/// The `XXH64` of one slice under a seed. The seed is zero where a format
/// names none.
///
/// It copies nothing, allocates nothing and does not panic.
#[must_use]
#[inline]
pub fn hash(seed: u64, input: &[u8]) -> u64 {
    let length = input.len() as u64;
    // A short input goes straight to its own copy of the last steps.
    if input.len() < STRIPE {
        return finalize(seed.wrapping_add(PRIME_5), length, input);
    }
    let (stripes, rest) = input.as_chunks();
    let mut accumulators = initial(seed);
    accumulate(&mut accumulators, stripes);
    finalize(converge(&accumulators), length, rest)
}

/// Hashes borrowed parts in order under `seed`, as if concatenated without
/// separators. Empty parts contribute no bytes. An empty iterator gives
/// [`hash`] of the empty slice. No allocation is needed by the hash.
/// Use [`Xxh64::finish_with`] to keep one prefix for several suffixes.
///
/// # Panics
///
/// Propagates a panic from the iterator.
///
/// # Examples
///
/// ```
/// use thin_rust_xxh64::{hash, hash_parts};
///
/// let parts: &[&[u8]] = &[b"a", b"", b"bc"];
/// assert_eq!(hash_parts(5, parts.iter().copied()), hash(5, b"abc"));
/// ```
#[must_use]
pub fn hash_parts<'a>(seed: u64, parts: impl IntoIterator<Item = &'a [u8]>) -> u64 {
    let mut parts = parts.into_iter();
    let Some(first) = parts.next() else {
        return hash(seed, &[]);
    };
    let Some(mut last) = parts.next() else {
        return hash(seed, first);
    };
    let mut state = Xxh64::with_seed(seed);
    state.update(first);
    for part in parts {
        state.update(last);
        last = part;
    }
    // An aligned prefix can borrow the tail. Otherwise complete the
    // pending stripe in the buffer we already own.
    if state.filled() == 0 {
        state.finish_with(last)
    } else {
        state.update(last);
        state.finish()
    }
}

const fn initial(seed: u64) -> [u64; 4] {
    [
        seed.wrapping_add(PRIME_1).wrapping_add(PRIME_2),
        seed.wrapping_add(PRIME_2),
        seed,
        seed.wrapping_sub(PRIME_1),
    ]
}

#[inline]
const fn round(accumulator: u64, lane: u64) -> u64 {
    accumulator
        .wrapping_add(lane.wrapping_mul(PRIME_2))
        .rotate_left(31)
        .wrapping_mul(PRIME_1)
}

/// Takes whole stripes, one little-endian lane for each accumulator.
#[inline]
fn accumulate(accumulators: &mut [u64; 4], stripes: &[[u8; STRIPE]]) {
    for stripe in stripes {
        let lanes = stripe.as_chunks().0;
        accumulators[0] = round(accumulators[0], u64::from_le_bytes(lanes[0]));
        accumulators[1] = round(accumulators[1], u64::from_le_bytes(lanes[1]));
        accumulators[2] = round(accumulators[2], u64::from_le_bytes(lanes[2]));
        accumulators[3] = round(accumulators[3], u64::from_le_bytes(lanes[3]));
    }
}

/// Joins the four accumulators into one word.
#[inline]
fn converge(accumulators: &[u64; 4]) -> u64 {
    let mut result = accumulators[0]
        .rotate_left(1)
        .wrapping_add(accumulators[1].rotate_left(7))
        .wrapping_add(accumulators[2].rotate_left(12))
        .wrapping_add(accumulators[3].rotate_left(18));
    for &accumulator in accumulators {
        result = (result ^ round(0, accumulator))
            .wrapping_mul(PRIME_1)
            .wrapping_add(PRIME_4);
    }
    result
}

/// Adds the length, takes the bytes past the last stripe and mixes the bits.
#[inline]
fn finalize(start: u64, length: u64, tail: &[u8]) -> u64 {
    let mut result = start.wrapping_add(length);
    let (words, mut rest) = tail.as_chunks();
    for &word in words {
        result = (result ^ round(0, u64::from_le_bytes(word)))
            .rotate_left(27)
            .wrapping_mul(PRIME_1)
            .wrapping_add(PRIME_4);
    }
    if let Some((&word, bytes)) = rest.split_first_chunk() {
        result = (result ^ u64::from(u32::from_le_bytes(word)).wrapping_mul(PRIME_1))
            .rotate_left(23)
            .wrapping_mul(PRIME_2)
            .wrapping_add(PRIME_3);
        rest = bytes;
    }
    for &byte in rest {
        result = (result ^ u64::from(byte).wrapping_mul(PRIME_5))
            .rotate_left(11)
            .wrapping_mul(PRIME_1);
    }
    result ^= result >> 33;
    result = result.wrapping_mul(PRIME_2);
    result ^= result >> 29;
    result = result.wrapping_mul(PRIME_3);
    result ^ (result >> 32)
}

/// Compiles the examples of the README as documentation tests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeExamples;
