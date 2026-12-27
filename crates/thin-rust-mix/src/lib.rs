// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Integer mixers: from one 64-bit word to the next, for repeatable test data
//! and for spreading the bits of a key.
//!
//! | Need | Item |
//! |---|---|
//! | spread the bits of a word | [`splitmix64_finalize`] |
//! | the `SplitMix64` generator, whose state is a counter | [`splitmix64_next`] |
//! | a draw for an index, or from the draw before | [`splitmix64_step`] |
//! | a number from −1 to below 1 | [`signed_unit`] and its stream forms |
//! | the linear congruential generator of MMIX | [`lcg64_next`] |
//!
//! ```
//! use thin_rust_mix::{signed_unit, splitmix64_next, splitmix64_step};
//!
//! let mut state = 0;
//! assert_eq!(splitmix64_next(&mut state), 0xe220_a839_7b1d_cdaf);
//! assert_eq!(splitmix64_step(0), 0xe220_a839_7b1d_cdaf);
//! assert_eq!(signed_unit(1 << 62), -0.5);
//! ```
//!
//! `SplitMix64` has two sources. The counter as the state and its increment are
//! from Steele, Lea and Flood, "Fast Splittable Pseudorandom Number
//! Generators" (OOPSLA 2014,
//! [doi:10.1145/2660193.2660195](https://doi.org/10.1145/2660193.2660195)).
//! The function that mixes the counter is variant 13 of David Stafford's
//! [Better Bit Mixing](https://zimbry.blogspot.com/2011/09/better-bit-mixing-improving-on.html).
//! The generator in the paper mixes with other constants, so its outputs differ
//! from these. The combination here gives the outputs that the Rosetta Code
//! task [Pseudo-random numbers/Splitmix64](https://rosettacode.org/wiki/Pseudo-random_numbers/Splitmix64)
//! lists.
//!
//! Two streams are built from its parts, and one does not replace the other:
//!
//! * [`splitmix64_next`] has a counter as its state, so it visits every state
//!   before it repeats one.
//! * [`splitmix64_step`] takes its own output as the next state, so the state
//!   is the mixed word. Each word has one successor and one predecessor, and
//!   the length of a cycle is not known.
//!
//! Every function gives the same result on every target, bit for bit, so test
//! data made from a seed can be made again anywhere. Nothing here is secret:
//! one output of a `SplitMix64` stream gives away its state.
//!
//! # Cost
//!
//! A few arithmetic instructions per draw. Nothing allocates, fails or
//! panics. The crate links `core` only, has no dependency and no feature, and
//! reads no environment variable. It contains no unsafe code.

#![forbid(unsafe_code)]
#![no_std]

/// The increment of `SplitMix64`: 2^64 divided by the golden ratio, rounded
/// down. It is odd, so adding it again and again visits every word.
///
/// It is also the constant to add between words where a caller builds a hash
/// of several words from [`splitmix64_finalize`].
pub const GOLDEN_GAMMA: u64 = 0x9e37_79b9_7f4a_7c15;

/// The output function of `SplitMix64`, which spreads each bit of `word` over
/// the result. It is variant 13 of Stafford's mixers.
///
/// Two different words never give the same result. Zero gives zero. Where zero
/// is a likely input, use [`splitmix64_step`], which adds [`GOLDEN_GAMMA`]
/// first.
#[must_use]
pub const fn splitmix64_finalize(word: u64) -> u64 {
    let mut word = word;
    word = (word ^ (word >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    word = (word ^ (word >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    word ^ (word >> 31)
}

/// The next output of the `SplitMix64` generator.
///
/// `state` starts as the seed, and any seed is allowed. The call adds
/// [`GOLDEN_GAMMA`] to it and returns [`splitmix64_finalize`] of the sum. The
/// state after `n` calls is therefore the seed plus `n` times
/// [`GOLDEN_GAMMA`], modulo 2^64, and a caller can start anywhere in the
/// stream.
#[must_use]
pub const fn splitmix64_next(state: &mut u64) -> u64 {
    *state = state.wrapping_add(GOLDEN_GAMMA);
    splitmix64_finalize(*state)
}

/// [`splitmix64_finalize`] of `state` plus [`GOLDEN_GAMMA`].
///
/// Pass an index to draw a word for it, or pass each result back in for a
/// stream. From one seed that stream has the first output of
/// [`splitmix64_next`] and then goes its own way. Two different states never
/// give the same result.
#[must_use]
pub const fn splitmix64_step(state: u64) -> u64 {
    splitmix64_finalize(state.wrapping_add(GOLDEN_GAMMA))
}

/// The word at zero-based `index` in the counter stream from `seed`.
/// Index zero gives the first [`splitmix64_next`] draw. The counter wraps
/// modulo 2^64. This does not follow the feedback stream of [`splitmix64_step`].
#[must_use]
pub const fn splitmix64_at(seed: u64, index: u64) -> u64 {
    splitmix64_step(seed.wrapping_add(index.wrapping_mul(GOLDEN_GAMMA)))
}

/// Fill `out` in order, advancing `state` once per word as [`splitmix64_next`] does.
#[inline]
pub fn fill_splitmix64(state: &mut u64, out: &mut [u64]) {
    for word in out {
        *word = splitmix64_next(state);
    }
}

/// Fill `out` directly with successive [`signed_unit_next`] draws.
#[inline]
pub fn fill_signed_unit(state: &mut u64, out: &mut [f64]) {
    for number in out {
        *number = signed_unit_next(state);
    }
}

/// Fill `out` as [`signed_unit_next_nonzero`] does, replacing each zero
/// with the supplied value, including its sign and payload bits.
#[inline]
pub fn fill_signed_unit_nonzero(state: &mut u64, out: &mut [f64], substitute: f64) {
    for number in out {
        *number = signed_unit_next_nonzero(state, substitute);
    }
}

/// A number from −1 to below 1, from a word that a generator drew.
///
/// The top 53 bits of `bits` count steps of 2^−52 up from −1, and the low 11
/// bits are ignored. No step of the arithmetic rounds, so the result has the
/// same bits on every target. A zero is always the positive one.
#[must_use]
pub const fn signed_unit(bits: u64) -> f64 {
    #[expect(clippy::cast_precision_loss, reason = "53 bits fit in the significand")]
    let count = (bits >> 11) as f64;
    // EPSILON is 2^-52. The product and the difference are multiples of it that
    // are no greater than 2, so the type holds both.
    count * f64::EPSILON - 1.0
}

/// [`signed_unit`] of `bits`, with `substitute` in place of zero.
///
/// It is for data that a zero would spoil, such as the parts of a vector whose
/// length a caller divides by. Zero comes from the draws whose top 53 bits are
/// 2^52. Every other draw keeps its number. `substitute` is returned as it is
/// and not checked.
#[must_use]
pub const fn signed_unit_nonzero(bits: u64, substitute: f64) -> f64 {
    let value = signed_unit(bits);
    if value == 0.0 { substitute } else { value }
}

/// [`signed_unit`] of the next output of [`splitmix64_next`].
#[must_use]
pub const fn signed_unit_next(state: &mut u64) -> f64 {
    signed_unit(splitmix64_next(state))
}

/// [`signed_unit_nonzero`] of the next output of [`splitmix64_next`].
#[must_use]
pub const fn signed_unit_next_nonzero(state: &mut u64, substitute: f64) -> f64 {
    signed_unit_nonzero(splitmix64_next(state), substitute)
}

/// [`signed_unit`] of [`splitmix64_step`], whose result becomes the state.
///
/// From one seed this is not the stream of [`signed_unit_next`].
#[must_use]
pub const fn signed_unit_step(state: &mut u64) -> f64 {
    *state = splitmix64_step(*state);
    signed_unit(*state)
}

/// [`signed_unit_nonzero`] of [`splitmix64_step`], whose result becomes the
/// state.
#[must_use]
pub const fn signed_unit_step_nonzero(state: &mut u64, substitute: f64) -> f64 {
    *state = splitmix64_step(*state);
    signed_unit_nonzero(*state, substitute)
}

/// The multiplier of the linear congruential generator of MMIX, from Knuth,
/// "The Art of Computer Programming", volume 2.
pub const LCG64_MULTIPLIER: u64 = 6_364_136_223_846_793_005;

/// The increment that MMIX pairs with [`LCG64_MULTIPLIER`].
pub const LCG64_MMIX_INCREMENT: u64 = 1_442_695_040_888_963_407;

/// One step of a linear congruential generator modulo 2^64.
///
/// `state` becomes `state × LCG64_MULTIPLIER + increment`, and the function
/// returns it. With an odd increment, such as [`LCG64_MMIX_INCREMENT`] or 1,
/// the generator visits every word before it repeats one.
///
/// The low bits are weak: the lowest one only alternates. Take the high bits
/// for a small range. Prefer [`splitmix64_next`] unless the data must equal
/// what this generator made before.
#[must_use]
pub const fn lcg64_next(state: &mut u64, increment: u64) -> u64 {
    *state = state.wrapping_mul(LCG64_MULTIPLIER).wrapping_add(increment);
    *state
}

/// Compiles the examples of the README as documentation tests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeExamples;
