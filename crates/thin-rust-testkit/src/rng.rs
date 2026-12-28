// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Repeatable pseudo-random streams for tests and benchmarks.
//!
//! One seed gives one stream, on every run and every target. A test names the
//! seed, so a failure can be made again.
//!
//! * [`SplitMix64`] expands a seed and serves most fixtures. Its functions are
//!   those of [`thin_rust_mix`].
//! * [`Xoshiro256`] is `xoshiro256**`, seeded through [`SplitMix64`]. It draws
//!   without modulo bias.
//! * [`xorshift64_next`] and [`lcg64_next`] make data that a fixture was built
//!   from again, bit for bit. A new test draws from the other two.
//!
//! Nothing here is secret: a few outputs give away the state.

#![expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "an index is below the length it came from, and 53 bits fit in the significand"
)]

pub use thin_rust_mix::{
    LCG64_MMIX_INCREMENT, LCG64_MULTIPLIER, lcg64_next, signed_unit, signed_unit_next,
    signed_unit_next_nonzero, signed_unit_nonzero, signed_unit_step, signed_unit_step_nonzero,
    splitmix64_next, splitmix64_step,
};

/// One step of Marsaglia's `xorshift64` with the shift triple `(13, 7, 17)`:
/// `state` is advanced and the new state is the output.
///
/// The recurrence is from Marsaglia, "Xorshift RNGs", Journal of Statistical
/// Software 8(14), 2003. A zero state stays zero, so seed with another value.
#[must_use]
pub const fn xorshift64_next(state: &mut u64) -> u64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    *state
}

/// `len` values in `[-1, 1)` from the [`splitmix64_next`] counter stream
/// started at `seed`, drawn with [`signed_unit_next`].
#[must_use]
pub fn signed_unit_stream(len: usize, seed: u64) -> Vec<f64> {
    let mut state = seed;
    (0..len).map(|_| signed_unit_next(&mut state)).collect()
}

/// A deterministic permutation of `items` selected by `seed`.
///
/// An unbiased Fisher-Yates shuffle over [`Xoshiro256::up_to`], which redraws rather
/// than reducing modulo the bound, seeded through [`SplitMix64`] like every
/// [`Xoshiro256`]. The same `seed` yields the same order on every target, so a test that
/// asserts an order-independence law names the seed that broke it.
#[must_use]
pub fn permute<T: Clone>(items: &[T], seed: u64) -> Vec<T> {
    let mut out = items.to_vec();
    shuffle(&mut out, seed);
    out
}

/// Reorders `items` in place, in the same seeded order as [`permute`].
/// Allocates nothing and works for items that cannot be cloned.
pub fn shuffle<T>(items: &mut [T], seed: u64) {
    let mut rng = Xoshiro256::from_seed(seed);
    for i in (1..items.len()).rev() {
        // `i` widens losslessly to `u64`, and a draw in `0..=i` narrows back.
        let j = rng.up_to(i as u64) as usize;
        items.swap(i, j);
    }
}

/// `SplitMix64` (Steele, Lea and Flood): a seed expander and a strong 64-bit
/// finaliser.
#[derive(Debug, Clone)]
pub struct SplitMix64(u64);

impl SplitMix64 {
    /// A generator seeded at `seed`.
    #[must_use]
    pub const fn new(seed: u64) -> Self {
        Self(seed)
    }

    /// Fill a slice with little-endian words. A partial last word consumes
    /// one full draw. An empty slice consumes none.
    pub fn fill_bytes(&mut self, out: &mut [u8]) {
        le_words(out, || self.next_u64());
    }

    /// The next 64-bit output.
    #[must_use]
    pub const fn next_u64(&mut self) -> u64 {
        splitmix64_next(&mut self.0)
    }

    /// The next output reduced modulo `bound`: a value in `0..bound`.
    ///
    /// Plain modulo reduction, bias and all, because the fixed-seed corpora
    /// built on it are pinned to exactly these values; a caller that needs an
    /// unbiased draw uses [`Xoshiro256::up_to`].
    ///
    /// # Panics
    ///
    /// When `bound` is zero: there is no value below it.
    #[must_use]
    pub const fn below(&mut self, bound: u64) -> u64 {
        self.next_u64() % bound
    }

    /// [`Self::below`] for an index into a collection of `len` elements.
    ///
    /// # Panics
    ///
    /// When `len` is zero.
    #[must_use]
    pub const fn below_usize(&mut self, len: usize) -> usize {
        // A `usize` widens losslessly to `u64` on every supported target, and a
        // value below `len` narrows back.
        (self.below(len as u64)) as usize
    }
}

/// `xoshiro256**` (Blackman and Vigna), seeded through [`SplitMix64`] as its
/// authors recommend so that no seed yields the all-zero state.
#[derive(Debug, Clone)]
pub struct Xoshiro256 {
    s: [u64; 4],
}

impl Xoshiro256 {
    /// A generator seeded at `seed`, expanded into the four-word state
    /// through [`SplitMix64`].
    #[must_use]
    pub const fn from_seed(seed: u64) -> Self {
        let mut expander = SplitMix64::new(seed);
        Self {
            s: [
                expander.next_u64(),
                expander.next_u64(),
                expander.next_u64(),
                expander.next_u64(),
            ],
        }
    }

    /// A generator over an explicit state, for a test of the recurrence alone.
    #[cfg(test)]
    pub(crate) const fn from_state(s: [u64; 4]) -> Self {
        Self { s }
    }

    /// Fill a slice with little-endian words. A partial last word consumes
    /// one full draw. An empty slice consumes none.
    pub fn fill_bytes(&mut self, out: &mut [u8]) {
        le_words(out, || self.next_u64());
    }

    /// The next 64-bit output.
    #[must_use]
    pub const fn next_u64(&mut self) -> u64 {
        let result = self.s[1].wrapping_mul(5).rotate_left(7).wrapping_mul(9);
        let t = self.s[1] << 17;
        self.s[2] ^= self.s[0];
        self.s[3] ^= self.s[1];
        self.s[1] ^= self.s[2];
        self.s[0] ^= self.s[3];
        self.s[2] ^= t;
        self.s[3] = self.s[3].rotate_left(45);
        result
    }

    /// A uniform value in `0..=max`, without modulo bias: draws below
    /// `2^64 mod (max + 1)` are redrawn.
    #[must_use]
    pub const fn up_to(&mut self, max: u64) -> u64 {
        if max == u64::MAX {
            return self.next_u64();
        }
        let range = max + 1;
        let threshold = range.wrapping_neg() % range;
        loop {
            let value = self.next_u64();
            if value >= threshold {
                return value % range;
            }
        }
    }

    /// A uniform `f64` in `[0, 1)` from the top 53 bits.
    #[must_use]
    pub fn unit(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
    }
}

/// The first `length` bytes of the little-endian `u64` stream of the
/// [`Xoshiro256`] seeded at `seed`.
#[must_use]
pub fn xoshiro256_bytes(length: usize, seed: u64) -> Vec<u8> {
    let mut bytes = vec![0; length];
    Xoshiro256::from_seed(seed).fill_bytes(&mut bytes);
    bytes
}

/// The first `length` bytes of the little-endian `SplitMix64` `next` stream
/// ([`splitmix64_next`]) from `seed`.
#[must_use]
pub fn splitmix64_bytes(length: usize, seed: u64) -> Vec<u8> {
    let mut bytes = vec![0; length];
    SplitMix64::new(seed).fill_bytes(&mut bytes);
    bytes
}

fn le_words(out: &mut [u8], mut next: impl FnMut() -> u64) {
    let (words, tail) = out.as_chunks_mut::<8>();
    for word in words {
        *word = next().to_le_bytes();
    }
    if !tail.is_empty() {
        tail.copy_from_slice(&next().to_le_bytes()[..tail.len()]);
    }
}

#[cfg(test)]
mod tests {
    use super::Xoshiro256;

    #[test]
    fn xoshiro256_starstar_follows_the_published_recurrence() {
        // The first output from the state [1, 2, 3, 4] is rotl(2 * 5, 7) * 9.
        let mut generator = Xoshiro256::from_state([1, 2, 3, 4]);
        assert_eq!(generator.next_u64(), 11_520);
        assert_eq!(generator.next_u64(), 0);
        assert_eq!(generator.next_u64(), 1_509_978_240);
    }
}
