// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The processor-specific compression functions: the only code in the crate
//! allowed `unsafe`.
//!
//! A hardware kernel is a safe `#[target_feature]` function behind a wrapper
//! that [`blocks`] hands out only once the processor is known to have the
//! features. The call in the wrapper is the only unsafe code. A WebAssembly
//! build has no kernel and no unsafe code.
//!
//! Each sixteen bytes of a block are read as one integer and split into the
//! lanes of a vector. The compiler makes one load of that, so no kernel needs
//! a pointer. Reading two 64-bit halves instead loads the upper half twice.

use crate::Sha1Backend;
use crate::portable;

/// Advances the state over every whole 64-byte block of the slice.
pub(crate) type Blocks = fn(&mut [u32; 5], &[u8]);

/// Whether this processor has every listed feature: as the named macro of the
/// standard library detects it with the `std` feature, as the build target
/// states without it.
#[cfg(any(
    target_arch = "x86_64",
    all(target_arch = "aarch64", target_endian = "little")
))]
macro_rules! has {
    ($detected:ident: $($feature:tt)+) => {{
        #[cfg(feature = "std")]
        let has = $(std::arch::$detected!($feature))&&+;
        #[cfg(not(feature = "std"))]
        let has = $(cfg!(target_feature = $feature))&&+;
        has
    }};
}

/// The compression function of `backend`, if this build and processor can run
/// it.
#[inline]
pub(crate) fn blocks(backend: Sha1Backend) -> Option<Blocks> {
    match backend {
        Sha1Backend::Portable => Some(portable::compress),
        #[cfg(target_arch = "x86_64")]
        Sha1Backend::X86Sha => {
            has!(is_x86_feature_detected: "sha" "sse4.1" "ssse3").then_some(detected as Blocks)
        }
        // The feature named sha2 covers FEAT_SHA1.
        #[cfg(all(target_arch = "aarch64", target_endian = "little"))]
        Sha1Backend::Aarch64Sha1 => {
            has!(is_aarch64_feature_detected: "sha2" "neon").then_some(detected as Blocks)
        }
        // A path of another target.
        _ => None,
    }
}

/// The safe entry to the kernel of this processor family.
#[cfg(any(
    target_arch = "x86_64",
    all(target_arch = "aarch64", target_endian = "little")
))]
fn detected(state: &mut [u32; 5], blocks: &[u8]) {
    #[cfg(target_arch = "aarch64")]
    use aarch64::sha1_kernel;
    #[cfg(target_arch = "x86_64")]
    use x86_64::sha1_kernel;

    // SAFETY: the kernel needs only the processor features it is compiled
    // for. This function escapes only through `blocks`, which hands it out
    // once `has!` has established them: `sha`, `sse4.1` and `ssse3` on
    // x86-64, `sha2` and `neon` on 64-bit Arm.
    unsafe { sha1_kernel(state, blocks) }
}

/// The SHA extensions.
#[cfg(target_arch = "x86_64")]
mod x86_64 {
    use core::arch::x86_64::{
        __m128i, _mm_add_epi32, _mm_extract_epi32, _mm_set_epi8, _mm_set_epi32, _mm_set_epi64x,
        _mm_sha1msg1_epu32, _mm_sha1msg2_epu32, _mm_sha1nexte_epu32, _mm_sha1rnds4_epu32,
        _mm_shuffle_epi8, _mm_xor_si128,
    };

    /// Four big-endian words of a block, the first in the top lane: the
    /// sixteen bytes in reverse order.
    #[inline]
    #[target_feature(enable = "ssse3")]
    #[expect(
        clippy::cast_possible_truncation,
        reason = "each cast takes one half of the sixteen bytes"
    )]
    fn quad(bytes: &[u8; 16]) -> __m128i {
        let reverse = _mm_set_epi8(0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15);
        let whole = u128::from_le_bytes(*bytes);
        _mm_shuffle_epi8(_mm_set_epi64x((whole >> 64) as i64, whole as i64), reverse)
    }

    /// FIPS 180-4 §6.1.2 on the SHA extensions.
    ///
    /// Register layout (Intel's): ABCD holds A in the top lane and D in the
    /// bottom; a message quad holds `W[4g]` in the top lane. `sha1rnds4` runs
    /// four rounds from ABCD and a quad whose top lane has E added; the E of
    /// the next four rounds is A of four rounds ago rotated by 30, which
    /// `sha1nexte` adds into the next quad's top lane. The schedule
    /// `W[t] = rotl1(W[t−3] ⊕ W[t−8] ⊕ W[t−14] ⊕ W[t−16])` for a quad is
    /// `sha1msg2(sha1msg1(Q[g−4], Q[g−3]) ⊕ Q[g−2], Q[g−1])`.
    #[target_feature(enable = "sha,sse4.1,ssse3")]
    pub(super) fn sha1_kernel(state: &mut [u32; 5], blocks: &[u8]) {
        let words = state.map(u32::cast_signed);
        let mut abcd = _mm_set_epi32(words[0], words[1], words[2], words[3]);
        let mut e = _mm_set_epi32(words[4], 0, 0, 0);
        for block in blocks.as_chunks::<64>().0 {
            let (quads, _) = block.as_chunks::<16>();
            let (abcd_start, e_start) = (abcd, e);
            let mut w = [
                quad(&quads[0]),
                quad(&quads[1]),
                quad(&quads[2]),
                quad(&quads[3]),
            ];
            // Rounds 0–3: E comes straight from the state.
            let mut previous = abcd;
            abcd = _mm_sha1rnds4_epu32::<0>(abcd, _mm_add_epi32(e, w[0]));
            // Rounds 4–79, four at a time; the function changes every 20
            // rounds.
            macro_rules! quads {
                ($($g:literal => $f:literal),* $(,)?) => {$(
                    if $g >= 4 {
                        w[$g % 4] = _mm_sha1msg2_epu32(
                            _mm_xor_si128(
                                _mm_sha1msg1_epu32(w[$g % 4], w[($g + 1) % 4]),
                                w[($g + 2) % 4],
                            ),
                            w[($g + 3) % 4],
                        );
                    }
                    let with_e = _mm_sha1nexte_epu32(previous, w[$g % 4]);
                    previous = abcd;
                    abcd = _mm_sha1rnds4_epu32::<$f>(abcd, with_e);
                )*};
            }
            quads!(
                1 => 0, 2 => 0, 3 => 0, 4 => 0,
                5 => 1, 6 => 1, 7 => 1, 8 => 1, 9 => 1,
                10 => 2, 11 => 2, 12 => 2, 13 => 2, 14 => 2,
                15 => 3, 16 => 3, 17 => 3, 18 => 3, 19 => 3,
            );
            // The final E is A of four rounds ago rotated by 30; the running
            // E sits in the top lane with zeros below, as `e_start` does.
            e = _mm_sha1nexte_epu32(previous, e_start);
            abcd = _mm_add_epi32(abcd, abcd_start);
        }
        *state = [
            _mm_extract_epi32::<3>(abcd),
            _mm_extract_epi32::<2>(abcd),
            _mm_extract_epi32::<1>(abcd),
            _mm_extract_epi32::<0>(abcd),
            _mm_extract_epi32::<3>(e),
        ]
        .map(i32::cast_unsigned);
    }
}

/// The Armv8 SHA1 instructions.
#[cfg(all(target_arch = "aarch64", target_endian = "little"))]
mod aarch64 {
    use core::arch::aarch64::{
        uint32x4_t, vaddq_u32, vdupq_n_u32, vdupq_n_u64, vgetq_lane_u32, vreinterpretq_u8_u64,
        vreinterpretq_u32_u8, vrev32q_u8, vsetq_lane_u32, vsetq_lane_u64, vsha1cq_u32, vsha1h_u32,
        vsha1mq_u32, vsha1pq_u32, vsha1su0q_u32, vsha1su1q_u32,
    };

    use crate::portable::K;

    /// Four big-endian words of a block, word `i` in lane `i`.
    #[inline]
    #[target_feature(enable = "neon")]
    #[expect(
        clippy::cast_possible_truncation,
        reason = "each cast takes one half of the sixteen bytes"
    )]
    fn quad(bytes: &[u8; 16]) -> uint32x4_t {
        let whole = u128::from_le_bytes(*bytes);
        let raw = vsetq_lane_u64::<1>((whole >> 64) as u64, vdupq_n_u64(whole as u64));
        vreinterpretq_u32_u8(vrev32q_u8(vreinterpretq_u8_u64(raw)))
    }

    /// FIPS 180-4 §6.1.2 on the Armv8 SHA1 instructions.
    ///
    /// Register layout (Arm's): lane 0 of ABCD is A, lane `i` of a message
    /// quad is `W[4g + i]`. `sha1c`/`sha1p`/`sha1m` run four rounds of Ch,
    /// Parity or Maj from ABCD, a scalar E and a quad with K already added;
    /// the E of the next four rounds is `sha1h(A)`, A rotated by 30. The
    /// schedule for a quad is
    /// `sha1su1(sha1su0(Q[g−4], Q[g−3], Q[g−2]), Q[g−1])`.
    #[target_feature(enable = "sha2,neon")]
    #[expect(
        clippy::many_single_char_names,
        reason = "the working variables have the names of FIPS 180-4"
    )]
    pub(super) fn sha1_kernel(state: &mut [u32; 5], blocks: &[u8]) {
        let [a, b, c, d, mut e] = *state;
        let mut abcd = vsetq_lane_u32::<3>(
            d,
            vsetq_lane_u32::<2>(c, vsetq_lane_u32::<1>(b, vdupq_n_u32(a))),
        );
        let k = K.map(|word| vdupq_n_u32(word));
        for block in blocks.as_chunks::<64>().0 {
            let (quads, _) = block.as_chunks::<16>();
            let (abcd_start, e_start) = (abcd, e);
            let mut w = [
                quad(&quads[0]),
                quad(&quads[1]),
                quad(&quads[2]),
                quad(&quads[3]),
            ];
            macro_rules! quads {
                ($($g:literal => $rounds:ident),* $(,)?) => {$(
                    if $g >= 4 {
                        w[$g % 4] = vsha1su1q_u32(
                            vsha1su0q_u32(w[$g % 4], w[($g + 1) % 4], w[($g + 2) % 4]),
                            w[($g + 3) % 4],
                        );
                    }
                    let with_k = vaddq_u32(w[$g % 4], k[$g / 5]);
                    let a = vgetq_lane_u32::<0>(abcd);
                    abcd = $rounds(abcd, e, with_k);
                    e = vsha1h_u32(a);
                )*};
            }
            quads!(
                0 => vsha1cq_u32, 1 => vsha1cq_u32, 2 => vsha1cq_u32, 3 => vsha1cq_u32,
                4 => vsha1cq_u32,
                5 => vsha1pq_u32, 6 => vsha1pq_u32, 7 => vsha1pq_u32, 8 => vsha1pq_u32,
                9 => vsha1pq_u32,
                10 => vsha1mq_u32, 11 => vsha1mq_u32, 12 => vsha1mq_u32, 13 => vsha1mq_u32,
                14 => vsha1mq_u32,
                15 => vsha1pq_u32, 16 => vsha1pq_u32, 17 => vsha1pq_u32, 18 => vsha1pq_u32,
                19 => vsha1pq_u32,
            );
            abcd = vaddq_u32(abcd, abcd_start);
            e = e.wrapping_add(e_start);
        }
        *state = [
            vgetq_lane_u32::<0>(abcd),
            vgetq_lane_u32::<1>(abcd),
            vgetq_lane_u32::<2>(abcd),
            vgetq_lane_u32::<3>(abcd),
            e,
        ];
    }
}
