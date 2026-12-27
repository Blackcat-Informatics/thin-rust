// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The choice of the AES round, and its form in processor instructions: the only
//! code in the crate allowed `unsafe`.
//!
//! A [`Hardware`] value is the evidence that the processor has the instructions.
//! [`Aes::run`] compiles a whole piece of work for them, so that the rounds of one key
//! stand inline in one function. Every unsafe block is a call of a safe function
//! that is compiled for the instructions. A WebAssembly build has no kernel and no
//! unsafe code.

use crate::aes::{Aes, Work};

/// The choice of the round: that of the processor where there is one, and the
/// tables elsewhere.
pub(crate) struct Selected;

impl Selected {
    /// Does the work on the chosen form.
    #[inline]
    #[expect(clippy::unused_self, reason = "each form of the round is called alike")]
    pub(crate) fn run<W: Work>(self, work: W) -> W::Output {
        #[cfg(any(
            target_arch = "x86_64",
            all(target_arch = "aarch64", target_endian = "little")
        ))]
        {
            if let Some(aes) = hardware::Hardware::known() {
                return aes.run(work);
            }
            #[cfg(all(feature = "std", not(target_feature = "aes")))]
            return hardware::detection::run(work);
        }
        #[cfg(not(all(
            feature = "std",
            not(target_feature = "aes"),
            any(
                target_arch = "x86_64",
                all(target_arch = "aarch64", target_endian = "little")
            )
        )))]
        crate::aes::Table.run(work)
    }
}

#[cfg(any(
    target_arch = "x86_64",
    all(target_arch = "aarch64", target_endian = "little")
))]
mod hardware {
    #[cfg(target_arch = "aarch64")]
    use aarch64::{Block, join, round, split, xor};
    #[cfg(target_arch = "x86_64")]
    use x86_64::{Block, join, round, split, xor};

    use crate::aes::{Aes, Work};

    /// The round of the processor. A value exists only where the processor has the
    /// instructions: `aes` and `sse2` on x86-64, `aes` and `neon` on 64-bit Arm.
    #[derive(Clone, Copy)]
    pub(super) struct Hardware(());

    impl Hardware {
        /// The evidence, where the build states the instructions or an earlier
        /// detection found them.
        #[inline]
        pub(super) fn known() -> Option<Self> {
            #[cfg(any(not(feature = "std"), target_feature = "aes"))]
            let has = cfg!(target_feature = "aes");
            #[cfg(all(feature = "std", not(target_feature = "aes")))]
            let has = detection::has_found();
            has.then_some(Self(()))
        }
    }

    #[expect(
        clippy::inline_always,
        reason = "a round that is not inline costs a call in place of one instruction"
    )]
    impl Aes for Hardware {
        type Block = Block;

        #[inline(always)]
        fn block(self, low: u64, high: u64) -> Block {
            // SAFETY: the features of `join` are there, as `self` shows.
            unsafe { join(low, high) }
        }

        #[inline(always)]
        fn words(self, block: Block) -> (u64, u64) {
            // SAFETY: the features of `split` are there, as `self` shows.
            unsafe { split(block) }
        }

        #[inline(always)]
        fn xor(self, a: Block, b: Block) -> Block {
            // SAFETY: the features of `xor` are there, as `self` shows.
            unsafe { xor(a, b) }
        }

        #[inline(always)]
        fn round(self, state: Block, key: Block) -> Block {
            // SAFETY: the features of `round` are there, as `self` shows.
            unsafe { round(state, key) }
        }

        #[inline]
        fn run<W: Work>(self, work: W) -> W::Output {
            // SAFETY: `inside` needs only the processor features it is compiled
            // for, and `self` exists only where the processor has them.
            unsafe { inside(self, work) }
        }
    }

    /// Does the work in a function that is compiled for the instructions.
    #[inline]
    #[cfg_attr(target_arch = "x86_64", target_feature(enable = "aes,sse2"))]
    #[cfg_attr(target_arch = "aarch64", target_feature(enable = "aes,neon"))]
    fn inside<W: Work>(aes: Hardware, work: W) -> W::Output {
        work.run(aes)
    }

    /// The AES instructions of x86-64.
    #[cfg(target_arch = "x86_64")]
    mod x86_64 {
        use core::arch::x86_64::{
            __m128i, _mm_aesenc_si128, _mm_cvtsi128_si64, _mm_set_epi64x, _mm_unpackhi_epi64,
            _mm_xor_si128,
        };

        pub(super) type Block = __m128i;

        /// The register of two words, `low` in its lower half.
        #[inline]
        #[target_feature(enable = "aes,sse2")]
        pub(super) fn join(low: u64, high: u64) -> Block {
            _mm_set_epi64x(high.cast_signed(), low.cast_signed())
        }

        #[inline]
        #[target_feature(enable = "aes,sse2")]
        pub(super) fn split(block: Block) -> (u64, u64) {
            let high = _mm_unpackhi_epi64(block, block);
            let [low, high] = [block, high].map(|half| _mm_cvtsi128_si64(half).cast_unsigned());
            (low, high)
        }

        #[inline]
        #[target_feature(enable = "aes,sse2")]
        pub(super) fn xor(a: Block, b: Block) -> Block {
            _mm_xor_si128(a, b)
        }

        /// `aesenc` is the whole round, with the key added last.
        #[inline]
        #[target_feature(enable = "aes,sse2")]
        pub(super) fn round(state: Block, key: Block) -> Block {
            _mm_aesenc_si128(state, key)
        }
    }

    /// The AES instructions of 64-bit Arm.
    #[cfg(target_arch = "aarch64")]
    mod aarch64 {
        use core::arch::aarch64::{
            uint8x16_t, vaeseq_u8, vaesmcq_u8, vcombine_u64, vcreate_u64, vdupq_n_u8, veorq_u8,
            vgetq_lane_u64, vreinterpretq_u8_u64, vreinterpretq_u64_u8,
        };

        pub(super) type Block = uint8x16_t;

        /// The register of two words, `low` in its lower half.
        #[inline]
        #[target_feature(enable = "aes,neon")]
        pub(super) fn join(low: u64, high: u64) -> Block {
            vreinterpretq_u8_u64(vcombine_u64(vcreate_u64(low), vcreate_u64(high)))
        }

        #[inline]
        #[target_feature(enable = "aes,neon")]
        pub(super) fn split(block: Block) -> (u64, u64) {
            let words = vreinterpretq_u64_u8(block);
            (vgetq_lane_u64::<0>(words), vgetq_lane_u64::<1>(words))
        }

        #[inline]
        #[target_feature(enable = "aes,neon")]
        pub(super) fn xor(a: Block, b: Block) -> Block {
            veorq_u8(a, b)
        }

        /// `aese` adds its key before `SubBytes` and `ShiftRows`, so it takes zeros,
        /// and the round key follows `aesmc`, which is `MixColumns`.
        #[inline]
        #[target_feature(enable = "aes,neon")]
        pub(super) fn round(state: Block, key: Block) -> Block {
            veorq_u8(vaesmcq_u8(vaeseq_u8(state, vdupq_n_u8(0))), key)
        }
    }

    /// Asks the standard library whether the processor has the AES instructions.
    #[cfg(any(test, all(feature = "std", not(target_feature = "aes"))))]
    fn detect() -> bool {
        #[cfg(target_arch = "x86_64")]
        let has = std::arch::is_x86_feature_detected!("aes");
        #[cfg(target_arch = "aarch64")]
        let has = std::arch::is_aarch64_feature_detected!("aes");
        has
    }

    /// The stored answer of [`detect`].
    #[cfg(all(feature = "std", not(target_feature = "aes")))]
    pub(super) mod detection {
        use std::sync::atomic::{AtomicU8, Ordering};

        use super::{Hardware, detect};
        use crate::aes::{Aes, Table, Work};

        pub(super) const UNKNOWN: u8 = 0;
        pub(super) const ABSENT: u8 = 1;
        pub(super) const PRESENT: u8 = 2;

        /// One of the three values above. `PRESENT` is written only after the
        /// detection found the instructions. Every thread finds the same answer, so
        /// the order of the writes does not matter.
        pub(super) static ANSWER: AtomicU8 = AtomicU8::new(UNKNOWN);

        /// Whether a detection has found the instructions.
        #[inline]
        pub(super) fn has_found() -> bool {
            ANSWER.load(Ordering::Relaxed) == PRESENT
        }

        /// Does the work where the instructions are absent, or not detected yet. It
        /// stands out of line, so that a caller holds one comparison and two calls.
        #[inline(never)]
        pub(in super::super) fn run<W: Work>(work: W) -> W::Output {
            if ANSWER.load(Ordering::Relaxed) == UNKNOWN {
                let answer = if detect() { PRESENT } else { ABSENT };
                ANSWER.store(answer, Ordering::Relaxed);
            }
            match Hardware::known() {
                Some(aes) => aes.run(work),
                None => Table.run(work),
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use thin_rust_testkit::rng::{Xoshiro256, xoshiro256_bytes};

        use super::{Hardware, detect};
        use crate::aes::{Aes, Table};
        use crate::engine::{Finish, HashOne, Whole, Wide, Word, Write};

        /// Every piece of work, on slices of every way that one is taken. The test
        /// fails on a processor without the instructions, where it would compare
        /// nothing.
        #[test]
        fn the_instructions_and_the_tables_agree() {
            assert!(detect(), "no AES instructions here: nothing is compared");
            let aes = Hardware(());
            let mut rng = Xoshiro256::from_seed(0x6165_7320_726f_756e);
            // Each work gives the same result and leaves the same state.
            macro_rules! agree {
                ($state:ident, $work:expr) => {{
                    let start = $state;
                    let found = (aes.run($work), $state);
                    $state = start;
                    assert_eq!(found, (Table.run($work), $state));
                }};
            }
            for len in 0..600 {
                let wide = u128::from(rng.next_u64()) << 64 | u128::from(rng.next_u64());
                let mut state = wide.to_le_bytes();
                let word = rng.next_u64();
                let bytes = xoshiro256_bytes(len, rng.next_u64());
                let bytes = bytes.as_slice();
                let [tag, ..] = word.to_le_bytes();
                let progress = &mut |_| Ok::<_, ()>(());
                agree!(state, Word(&mut state, word));
                agree!(state, Wide(&mut state, wide));
                agree!(
                    state,
                    Write {
                        state: &mut state,
                        bytes,
                        progress
                    }
                );
                agree!(state, Finish(&state));
                agree!(state, HashOne((word, bytes, tag)));
                if len > 16 {
                    agree!(
                        state,
                        Whole {
                            tag,
                            bytes,
                            progress
                        }
                    );
                }
            }
        }

        /// A processor without the instructions gives the same hashes, through the
        /// path that such a processor takes.
        #[cfg(all(feature = "std", not(target_feature = "aes")))]
        #[test]
        fn a_processor_without_the_instructions_gives_the_same_hashes() {
            use core::hash::{BuildHasher, Hasher};

            use crate::{FixedHasher, FixedState};

            use std::sync::atomic::Ordering;

            use super::detection::{ABSENT, ANSWER, PRESENT, UNKNOWN};

            // The answer after the hashes shows which path they took.
            let hashes = |answer| {
                ANSWER.store(answer, Ordering::Relaxed);
                let bytes = xoshiro256_bytes(200, 0x7461_626c_6573);
                let hashes = [0, 3, 16, 17, 32, 33, 64, 65, 200].map(|len| {
                    let bytes = &bytes[..len];
                    let mut hasher = FixedHasher::default();
                    hasher.write(bytes);
                    hasher.write_u32(7);
                    let one = FixedState::new().hash_one((len as u64, bytes));
                    (hasher.finish(), one, FixedHasher::hash_terminal(1, bytes))
                });
                (hashes, ANSWER.load(Ordering::Relaxed))
            };
            let (expected, answer) = hashes(UNKNOWN);
            assert_eq!(answer, if detect() { PRESENT } else { ABSENT });
            assert_eq!(hashes(ABSENT), (expected, ABSENT));
            ANSWER.store(UNKNOWN, Ordering::Relaxed);
        }
    }
}
