// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! A fast hasher with fixed keys, for maps and sets in memory whose behavior
//! must not depend on a random seed.
//!
//! [`FixedHasher`] implements [`Hasher`] and [`FixedState`] implements
//! [`BuildHasher`], so the standard maps and sets take [`FixedState`] as their
//! state.
//!
//! ```
//! use std::collections::HashMap;
//!
//! use thin_rust_fixed_hash::{FixedState, hash_one};
//!
//! let mut map: HashMap<&str, u32, FixedState> = HashMap::default();
//! map.insert("http://example.org/p", 1);
//! assert_eq!(map["http://example.org/p"], 1);
//!
//! // The same value in every run and on every target.
//! assert_eq!(hash_one(&1_u32), 0x563f_9d7e_73f4_1365);
//! ```
//!
//! # No protection against chosen keys
//!
//! The keys are constants of the source, and anyone can read them. Someone who
//! chooses the keys of a map can choose them to collide, and each lookup then
//! walks through all of them. Use a hasher with a random seed, such as the
//! default of the standard library, for a map whose keys come from outside the
//! program and that an opponent can fill: the fields of a request, the names in
//! an uploaded file, the cookies of a session, the addresses of a network peer.
//!
//! # Where the value is the same
//!
//! There is one function and one path. The same calls of [`Hasher`] methods with
//! the same values give the same result in every run, in every build and on every
//! target of one release, 32-bit and big-endian targets included. A `usize` counts
//! as a `u64`.
//!
//! * A later release may compute another function. Never store a hash, send it or
//!   use it as the identity of data. `thin-rust-xxh64` and `thin-rust-fnv` hold
//!   functions that a specification fixes, and `thin-rust-sha2` one that also
//!   resists an opponent.
//! * The `Hash` implementation of a type chooses the calls. The standard library
//!   passes a slice of integers wider than a byte as bytes in the order of the
//!   target, and may change its calls in any release.
//! * The iteration order of a standard map also depends on its capacity, its
//!   history and the version of the standard library. It is the same in two runs
//!   of one program that make the same calls. Sort where the order itself matters.
//!
//! # The function
//!
//! The state is one word of 64 bits. Its one operation is the folded multiply: the
//! low and the high half of a 128-bit product, joined by exclusive or, with an
//! odd key as the multiplier.
//!
//! * An integer of up to 64 bits is one fold.
//! * A slice or a `u128` becomes two words, which are two folds side by side. A
//!   slice also brings a term of its length.
//! * A slice of up to 16 bytes is packed into the two words, one of 17 to 32
//!   takes two folds more, and a longer one runs through four lanes.
//! * [`finish`](Hasher::finish) is one last fold.
//!
//! # Cost
//!
//! Nothing allocates. [`pack_short_bytes`] panics for more than 16 bytes, and
//! nothing else panics. The crate links `core` only, has no feature, depends on
//! `thin-rust-mix` alone and reads no environment variable. It contains no unsafe
//! code.

#![forbid(unsafe_code)]
#![no_std]

#[cfg(test)]
extern crate std;

mod fold;
mod keys;
mod slice;

use core::convert::Infallible;
use core::hash::{BuildHasher, Hash, Hasher};

use fold::fold;
use keys::{FIN_M, FIN_X, K_A, K_B, LEN_M, LEN_X, PAIR_X, SEED};

/// The hasher. The start page of this crate states its limits.
///
/// [`FixedHasher::default`] always starts from the same state. An integer of up
/// to 64 bits is extended with zeros, so `write_u8(1)` and `write_u64(1)` count
/// as the same word.
#[derive(Clone, Debug)]
pub struct FixedHasher {
    state: u64,
}

impl FixedHasher {
    #[inline]
    const fn word(&mut self, word: u64) {
        self.state = fold(self.state ^ word, K_A);
    }

    #[inline]
    const fn pair(&mut self, first: u64, second: u64, extra: u64) {
        // A fold keeps zero and all ones for every key. Without an offset on
        // the second word, ordinary fields of zeros or ones would cancel
        // between two updates.
        self.state = fold(self.state ^ first, K_A) ^ fold(second ^ PAIR_X, K_B) ^ extra;
    }

    /// The hash of a tagged slice that is the whole key of a table.
    ///
    /// For a slice over 16 bytes it takes fewer steps than a hasher that gets
    /// the tag and then the slice, and gives another value.
    #[must_use]
    #[inline]
    pub fn hash_terminal(tag: u8, bytes: &[u8]) -> u64 {
        let Ok(hash) = Self::try_hash_terminal(tag, bytes, &mut |_| Ok::<_, Infallible>(()));
        hash
    }

    /// [`hash_terminal`](Self::hash_terminal), with a say for the caller between
    /// blocks.
    ///
    /// `progress` is called with zero before the work and before the result, and
    /// with the size of each block before its bytes are read. A block has at most
    /// 32 bytes. A last block that is not full still counts 32 for a slice over
    /// 16 bytes.
    ///
    /// ```
    /// use thin_rust_fixed_hash::FixedHasher;
    ///
    /// let key = b"http://example.org/subject";
    /// let hash = FixedHasher::try_hash_terminal(0, key, &mut |_| Ok::<_, ()>(()));
    /// assert_eq!(hash, Ok(FixedHasher::hash_terminal(0, key)));
    /// ```
    ///
    /// # Errors
    ///
    /// The first error of `progress`, as it is. `progress` is not called again.
    #[inline]
    pub fn try_hash_terminal<E>(
        tag: u8,
        bytes: &[u8],
        progress: &mut (impl FnMut(u64) -> Result<(), E> + ?Sized),
    ) -> Result<u64, E> {
        progress(0)?;
        let hash = if bytes.len() <= 16 {
            // Few keys exist at these lengths, and they need both stages of a
            // hasher to spread every bit.
            let mut hasher = Self::default();
            hasher.word(u64::from(tag));
            hasher.absorb(bytes, progress)?;
            hasher.finish()
        } else {
            // Nothing follows the slice, so its two words meet the tag and the
            // length at once. Each word passes a fold before they are joined.
            let (first, second) = slice::try_compress(bytes, progress)?;
            let domain = SEED
                ^ FIN_X
                ^ u64::from(tag).wrapping_mul(K_A)
                ^ (bytes.len() as u64).wrapping_mul(LEN_M);
            let lanes = fold(first ^ domain, K_A) ^ fold(second ^ domain.rotate_left(31), K_B);
            fold(lanes, FIN_M)
        };
        progress(0)?;
        Ok(hash)
    }

    /// [`write`](Hasher::write), with a say for the caller between blocks.
    ///
    /// `progress` is called as [`try_hash_terminal`](Self::try_hash_terminal)
    /// states. After a refusal the hasher is as it was before the call.
    ///
    /// ```
    /// use core::hash::Hasher;
    /// use thin_rust_fixed_hash::FixedHasher;
    ///
    /// let mut hasher = FixedHasher::default();
    /// let before = hasher.finish();
    /// assert_eq!(hasher.try_write(b"subject", &mut |_| Err("stop")), Err("stop"));
    /// assert_eq!(hasher.finish(), before);
    /// ```
    ///
    /// # Errors
    ///
    /// The first error of `progress`, as it is. `progress` is not called again.
    #[inline]
    pub fn try_write<E>(
        &mut self,
        bytes: &[u8],
        progress: &mut (impl FnMut(u64) -> Result<(), E> + ?Sized),
    ) -> Result<(), E> {
        let mut candidate = self.clone();
        progress(0)?;
        candidate.absorb(bytes, progress)?;
        progress(0)?;
        *self = candidate;
        Ok(())
    }

    #[inline]
    fn absorb<E>(
        &mut self,
        bytes: &[u8],
        progress: &mut (impl FnMut(u64) -> Result<(), E> + ?Sized),
    ) -> Result<(), E> {
        let (first, second) = slice::try_compress(bytes, progress)?;
        // The length stays outside both multiplies of the pair, so no choice of
        // bytes cancels a difference in length linearly.
        self.pair(first, second, fold(bytes.len() as u64 ^ LEN_X, LEN_M));
        Ok(())
    }
}

impl Default for FixedHasher {
    #[inline]
    fn default() -> Self {
        Self { state: SEED }
    }
}

impl Hasher for FixedHasher {
    #[inline]
    fn finish(&self) -> u64 {
        fold(self.state ^ FIN_X, FIN_M)
    }

    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        let Ok(()) = self.absorb(bytes, &mut |_| Ok::<_, Infallible>(()));
    }

    #[inline]
    fn write_u8(&mut self, value: u8) {
        self.word(u64::from(value));
    }

    #[inline]
    fn write_u16(&mut self, value: u16) {
        self.word(u64::from(value));
    }

    #[inline]
    fn write_u32(&mut self, value: u32) {
        self.word(u64::from(value));
    }

    #[inline]
    fn write_u64(&mut self, value: u64) {
        self.word(value);
    }

    #[inline]
    #[expect(clippy::cast_possible_truncation, reason = "the low half is meant")]
    fn write_u128(&mut self, value: u128) {
        self.pair(value as u64, (value >> 64) as u64, 0);
    }

    #[inline]
    fn write_usize(&mut self, value: usize) {
        self.word(value as u64);
    }
}

/// Makes each [`FixedHasher`] of a map or a set: the `S` of `HashMap<K, V, S>`.
///
/// All values are equal and make the same hasher, so maps that hold one can be
/// cloned and compared freely.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct FixedState(());

impl FixedState {
    /// The state, which is also the default.
    #[must_use]
    pub const fn new() -> Self {
        Self(())
    }
}

impl BuildHasher for FixedState {
    type Hasher = FixedHasher;

    #[inline]
    fn build_hasher(&self) -> FixedHasher {
        FixedHasher::default()
    }
}

/// The hash of `value` that a map with [`FixedState`] uses, for a table that
/// keeps an index of its own.
#[must_use]
#[inline]
pub fn hash_one<T: Hash + ?Sized>(value: &T) -> u64 {
    FixedState::new().hash_one(value)
}

/// At most 16 bytes as one integer, the first byte lowest and zeros above.
///
/// A key of several short fields can go to the hasher as one `u128` with its
/// lengths beside it, in place of one write for each field. Give the lengths to
/// the hasher too: the integer alone does not tell a zero byte at the end from
/// no byte.
///
/// ```
/// use thin_rust_fixed_hash::{hash_one, pack_short_bytes};
///
/// let (prefix, name) = (b"ex", b"subject");
/// let packed = pack_short_bytes(prefix) | (pack_short_bytes(name) << (8 * prefix.len()));
/// assert_eq!(packed, pack_short_bytes(b"exsubject"));
/// let key = (packed, prefix.len() as u32, name.len() as u32);
/// assert_ne!(hash_one(&key), hash_one(&(packed, 3_u32, 6_u32)));
/// ```
///
/// # Panics
///
/// Panics if `bytes` holds more than 16 bytes.
#[must_use]
#[inline]
pub fn pack_short_bytes(bytes: &[u8]) -> u128 {
    let len = bytes.len();
    assert!(len <= 16, "at most 16 bytes fit in one integer");
    // The first and the last part cover every length between one and two parts.
    // Where they overlap they hold the same bytes.
    if let (Some(first), Some(last)) = (bytes.first_chunk::<8>(), bytes.last_chunk::<8>()) {
        let (first, last) = (u64::from_le_bytes(*first), u64::from_le_bytes(*last));
        // At 8 bytes the shift is the whole word, which leaves nothing of it.
        #[expect(clippy::cast_possible_truncation, reason = "the length is at most 16")]
        let high = last.unbounded_shr(128 - 8 * len as u32);
        u128::from(first) | (u128::from(high) << 64)
    } else if let (Some(first), Some(last)) = (bytes.first_chunk::<4>(), bytes.last_chunk::<4>()) {
        let (first, last) = (u32::from_le_bytes(*first), u32::from_le_bytes(*last));
        u128::from(u64::from(first) | (u64::from(last) << (8 * (len - 4))))
    } else {
        match *bytes {
            [a, b, c] => u128::from(u32::from_le_bytes([a, b, c, 0])),
            [a, b] => u128::from(u16::from_le_bytes([a, b])),
            [a] => u128::from(a),
            _ => 0,
        }
    }
}

/// Compiles the examples of the README as documentation tests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeExamples;
