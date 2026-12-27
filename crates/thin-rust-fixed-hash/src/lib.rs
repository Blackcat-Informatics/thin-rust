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
//! assert_eq!(hash_one(&1_u32), 0x0317_b726_10c3_9957);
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
//! There is one function, and each way to compute it gives the same value. The same
//! calls of [`Hasher`] methods with the same values give the same result in every
//! run, in every build and on every target of one release, 32-bit and big-endian
//! targets included. A `usize` counts as a `u64` and an `isize` as an `i64`.
//!
//! * A later release may compute another function. Never store a hash, send it or
//!   use it as the identity of data. `thin-rust-xxh64` and `thin-rust-fnv` hold
//!   functions that a specification fixes, and `thin-rust-sha2` one that also
//!   resists an opponent.
//! * The `Hash` implementation of a type chooses the calls. The standard library
//!   passes a slice of integers wider than a byte as bytes in the order and the
//!   width of the target, and may change its calls in any release.
//! * The iteration order of a standard map also depends on its capacity, its
//!   history and the version of the standard library. It is the same in two runs
//!   of one program that make the same calls. Sort where the order itself matters.
//!
//! # The function
//!
//! The state is one block of 16 bytes. Its one operation is the encryption round of
//! AES (FIPS 197) with a fixed round key, after an exclusive or with the input.
//!
//! * An integer of any width is one round. It is extended with zeros, so equal
//!   numbers of two widths count as the same, unless they are negative: a signed
//!   integer counts as the unsigned one with its bits.
//! * A slice brings its length with it. One of up to 16 bytes is one round and one
//!   of up to 32 bytes two. A longer one runs through four lanes, with one round in
//!   each lane for every 64 bytes, and then into the state.
//! * An empty slice counts as the number zero.
//! * [`finish`](Hasher::finish) is two rounds and leaves the state as it is.
//! * A whole key of [`FixedHasher::hash_terminal`] with up to 16 bytes takes no AES
//!   round: the folded multiply alone computes it, which is the low and the high
//!   half of a 128-bit product, joined by exclusive or. A whole key of over 32 bytes
//!   ends in one such fold after the lanes.
//!
//! This is no encryption and no cryptographic hash.
//!
//! # How a round is computed
//!
//! * On x86-64 and on little-endian 64-bit Arm, the AES instructions of the
//!   processor compute it. A build whose target has them uses them directly. With
//!   the default feature `std`, every other build asks the standard library once
//!   whether the processor has them and keeps the answer.
//! * [`FixedState::hash_one`](BuildHasher::hash_one), which the standard maps and sets
//!   call, and [`hash_one`] read the kept answer once for each key. A caller that
//!   drives a [`FixedHasher`] itself pays for it in each call.
//! * Everywhere else, WebAssembly included, tables of 4,096 bytes compute it. A build
//!   without `std` takes them on every processor, unless its target has the
//!   instructions.
//!
//! The feature `std` adds no item and changes no value. The crate does not build for
//! x86-64 targets without hardware floating point, such as `x86_64-unknown-none`,
//! whose compiler refuses the vector types of the kernel.
//!
//! # Cost
//!
//! Nothing allocates. [`pack_short_bytes`] panics for more than 16 bytes, and
//! nothing else panics. The crate depends on `thin-rust-mix` alone and reads no
//! environment variable. The time of the tables can depend on the bytes of a key.
//!
//! # Unsafe code
//!
//! The private `kernel` module is the only one that may contain unsafe code. It
//! holds the calls of the functions compiled for the AES instructions, made only
//! once the processor is known to have them. The tables are built on every target
//! and contain no unsafe code. A build for WebAssembly, or for any target other than
//! x86-64 and little-endian 64-bit Arm, has none at all.

#![deny(unsafe_code)]
#![no_std]

#[cfg(any(test, feature = "std"))]
extern crate std;

mod aes;
mod engine;
mod fold;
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
mod keys;
mod slice;

use core::convert::Infallible;
use core::hash::{BuildHasher, Hash, Hasher};

use engine::{HashOne, START, State, Whole, Write, hasher};
use fold::fold;
use kernel::Selected;
use keys::{FIN_M, FIN_X, K_A, K_B, LEN_M, LEN_X, PAIR_X, SEED};

/// The hasher. The start page of this crate states its limits.
///
/// [`FixedHasher::default`] always starts from the same state. An integer is
/// extended with zeros, so `write_u8(1)`, `write_u64(1)` and `write_u128(1)`
/// count as the same number.
#[derive(Clone, Debug)]
pub struct FixedHasher {
    state: State,
}

impl FixedHasher {
    /// The hash of a tagged slice that is the whole key of a table.
    ///
    /// It takes fewer steps than a hasher that gets the tag and then the slice,
    /// and gives another value. A slice of up to 16 bytes takes no AES round: the
    /// folded multiply alone computes it.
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
    /// 64 bytes. A slice of 17 to 32 bytes counts as one block of 32, and each
    /// block of a longer one counts 64, also where it is not full.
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
            progress(bytes.len() as u64)?;
            short(tag, bytes)
        } else {
            Selected.run(Whole {
                tag,
                bytes,
                progress,
            })?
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
        Selected.run(Write {
            state: &mut candidate.state,
            bytes,
            progress,
        })?;
        progress(0)?;
        *self = candidate;
        Ok(())
    }
}

/// The hash of a tagged whole key of at most 16 bytes, which takes no AES round.
#[inline]
fn short(tag: u8, bytes: &[u8]) -> u64 {
    let (first, second) = slice::pack(bytes);
    let tagged = fold(SEED ^ u64::from(tag), K_A);
    // The length stays outside both multiplies of the pair, so no choice of
    // bytes cancels a difference in length linearly.
    let length = fold(bytes.len() as u64 ^ LEN_X, LEN_M);
    let joined = fold(tagged ^ first, K_A) ^ fold(second ^ PAIR_X, K_B) ^ length;
    fold(joined ^ FIN_X, FIN_M)
}

impl Default for FixedHasher {
    #[inline]
    fn default() -> Self {
        Self { state: START }
    }
}

impl Hasher for FixedHasher {
    hasher!(self, Selected);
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

    /// The hash of one key. The choice of the AES round is made once for it, and
    /// not in each call that the key makes.
    #[inline]
    fn hash_one<T: Hash>(&self, value: T) -> u64 {
        Selected.run(HashOne(value))
    }
}

/// The hash of `value` that a map with [`FixedState`] uses, for a table that
/// keeps an index of its own.
#[must_use]
#[inline]
pub fn hash_one<T: Hash + ?Sized>(value: &T) -> u64 {
    Selected.run(HashOne(value))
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
