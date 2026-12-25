// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The processor-specific compression functions: the only code in the crate
//! allowed `unsafe`.
//!
//! A hardware kernel is a safe `#[target_feature]` function behind a wrapper
//! that [`sha256`], [`sha512`] or [`sha256_batch`] hands out only once the
//! processor is known to have the features. The call in each wrapper is the
//! only unsafe code. A WebAssembly build has no kernel and no unsafe code.
//!
//! Vectors are loaded and stored through integers, which the compiler joins
//! into whole loads and stores, so no kernel needs a pointer.

use crate::batch::{Digests, LANES, Lanes};
use crate::portable::{compress32, compress64};
use crate::{Sha256Backend, Sha256BatchBackend, Sha512Backend};

/// Advances the state of SHA-224 or SHA-256 over the whole blocks of both
/// slices, in order.
pub(crate) type Sha256Blocks = fn(&mut [u32; 8], &[u8], &[u8]);
/// Advances the state of SHA-384 or SHA-512 over the whole blocks of both
/// slices, in order.
pub(crate) type Sha512Blocks = fn(&mut [u64; 8], &[u8], &[u8]);
/// The digests of the messages in the lanes. The count of blocks of a lane
/// includes its padding, and a lane with no blocks has no digest.
pub(crate) type Sha256Lanes = fn(&Lanes, &[u8; LANES]) -> Digests;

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
pub(crate) fn sha256(backend: Sha256Backend) -> Option<Sha256Blocks> {
    match backend {
        Sha256Backend::Portable => Some(compress32),
        #[cfg(target_arch = "x86_64")]
        Sha256Backend::X86Sha => has!(is_x86_feature_detected: "sha" "sse4.1" "ssse3")
            .then_some(sha256_detected as Sha256Blocks),
        #[cfg(all(target_arch = "aarch64", target_endian = "little"))]
        Sha256Backend::Aarch64Sha2 => has!(is_aarch64_feature_detected: "sha2" "neon")
            .then_some(sha256_detected as Sha256Blocks),
        // A path of another target.
        _ => None,
    }
}

/// The compression function of `backend`, if this build and processor can run
/// it.
#[inline]
pub(crate) fn sha512(backend: Sha512Backend) -> Option<Sha512Blocks> {
    match backend {
        Sha512Backend::Portable => Some(compress64),
        #[cfg(target_arch = "x86_64")]
        Sha512Backend::X86Sha512 => has!(is_x86_feature_detected: "sha512" "avx2")
            .then_some(sha512_detected::<true> as Sha512Blocks),
        #[cfg(target_arch = "x86_64")]
        Sha512Backend::X86Avx512Vl => has!(is_x86_feature_detected: "avx512f" "avx512vl" "bmi2")
            .then_some(sha512_detected::<false> as Sha512Blocks),
        // The feature named sha3 covers FEAT_SHA512 and FEAT_SHA3.
        #[cfg(all(target_arch = "aarch64", target_endian = "little"))]
        Sha512Backend::Aarch64Sha512 => has!(is_aarch64_feature_detected: "sha3" "neon")
            .then_some(sha512_detected::<false> as Sha512Blocks),
        // A path of another target.
        _ => None,
    }
}

/// The parallel function of `backend`, if it has one that this build and
/// processor can run.
#[inline]
pub(crate) fn sha256_batch(backend: Sha256BatchBackend) -> Option<Sha256Lanes> {
    match backend {
        #[cfg(target_arch = "x86_64")]
        Sha256BatchBackend::X86Avx512 => has!(is_x86_feature_detected: "avx512f" "avx512bw")
            .then_some(batch_detected as Sha256Lanes),
        // A path of another target, or one that takes a message at a time.
        _ => None,
    }
}

/// The safe entry to the SHA-256 kernel of this processor family.
#[cfg(any(
    target_arch = "x86_64",
    all(target_arch = "aarch64", target_endian = "little")
))]
fn sha256_detected(state: &mut [u32; 8], whole: &[u8], tail: &[u8]) {
    #[cfg(target_arch = "aarch64")]
    use aarch64::sha256_kernel;
    #[cfg(target_arch = "x86_64")]
    use x86_64::sha256_kernel;

    // SAFETY: the kernel needs only the processor features it is compiled
    // for. This function escapes only through `sha256`, which hands it out
    // once `has!` has established them: `sha`, `sse4.1` and `ssse3` on
    // x86-64, `sha2` and `neon` on 64-bit Arm.
    unsafe { sha256_kernel(state, whole, tail) }
}

/// The safe entry to the SHA-512 kernels of this processor family: the one on
/// the SHA-512 instructions of x86-64 when `ROUNDS`, the other one otherwise.
#[cfg(any(
    target_arch = "x86_64",
    all(target_arch = "aarch64", target_endian = "little")
))]
fn sha512_detected<const ROUNDS: bool>(state: &mut [u64; 8], whole: &[u8], tail: &[u8]) {
    #[cfg(target_arch = "aarch64")]
    use aarch64::sha512_kernel;
    #[cfg(target_arch = "x86_64")]
    use x86_64::sha512_kernel;

    // SAFETY: a kernel needs only the processor features it is compiled for.
    // This function escapes only through `sha512`, which hands out each form
    // once `has!` has established the features of the kernel that form runs:
    // `sha512` and `avx2` for `x86_64::sha512_rounds_kernel`, which is the
    // form with `ROUNDS`; `avx512f`, `avx512vl` and `bmi2` for
    // `x86_64::sha512_kernel` and `sha3` and `neon` for
    // `aarch64::sha512_kernel`, which are the forms without it.
    unsafe {
        #[cfg(target_arch = "x86_64")]
        if ROUNDS {
            return x86_64::sha512_rounds_kernel(state, whole, tail);
        }
        sha512_kernel(state, whole, tail);
    }
}

/// The safe entry to the kernel for sixteen messages.
#[cfg(target_arch = "x86_64")]
fn batch_detected(lanes: &Lanes, blocks: &[u8; LANES]) -> Digests {
    // SAFETY: the kernel needs only the processor features it is compiled
    // for, `avx512f` and `avx512bw`. This function escapes only through
    // `sha256_batch`, which hands it out once `has!` has established both.
    unsafe { x86_64::sha256_lanes(lanes, blocks) }
}

/// The SHA extensions, the SHA512 extension and AVX-512.
#[cfg(target_arch = "x86_64")]
#[expect(
    clippy::many_single_char_names,
    reason = "the working variables have the names of FIPS 180-4"
)]
mod x86_64 {
    use core::arch::x86_64::{
        __m128i, __m256i, __m512i, _mm_add_epi32, _mm_add_epi64, _mm_alignr_epi8,
        _mm_cvtsi128_si64, _mm_extract_epi32, _mm_extract_epi64, _mm_ror_epi64, _mm_set_epi8,
        _mm_set_epi32, _mm_set_epi64x, _mm_setzero_si128, _mm_sha256msg1_epu32,
        _mm_sha256msg2_epu32, _mm_sha256rnds2_epu32, _mm_shuffle_epi8, _mm_shuffle_epi32,
        _mm_srli_epi64, _mm_ternarylogic_epi64, _mm256_add_epi64, _mm256_alignr_epi8,
        _mm256_broadcastsi128_si256, _mm256_castsi256_si128, _mm256_extract_epi64,
        _mm256_extracti128_si256, _mm256_permute2x128_si256, _mm256_set_epi64x,
        _mm256_setzero_si256, _mm256_sha512msg1_epi64, _mm256_sha512msg2_epi64,
        _mm256_sha512rnds2_epi64, _mm256_shuffle_epi8, _mm512_add_epi32, _mm512_broadcast_i32x4,
        _mm512_castsi512_si256, _mm512_mask_add_epi32, _mm512_ror_epi32, _mm512_set_epi64,
        _mm512_set1_epi32, _mm512_setzero_si512, _mm512_shuffle_epi8, _mm512_shuffle_i32x4,
        _mm512_srli_epi32, _mm512_ternarylogic_epi32, _mm512_unpackhi_epi32, _mm512_unpackhi_epi64,
        _mm512_unpacklo_epi32, _mm512_unpacklo_epi64,
    };

    use crate::batch::{Digests, LANE_LEN, LANES, Lanes};
    use crate::portable::{IV256, K32, K64};

    /// Four words as a vector, word `i` in lane `i`.
    #[inline]
    #[target_feature(enable = "sse2")]
    fn four(words: &[u32; 4]) -> __m128i {
        let [a, b, c, d] = words.map(u32::cast_signed);
        _mm_set_epi32(d, c, b, a)
    }

    /// Four big-endian words of a block, word `i` in lane `i`.
    #[inline]
    #[target_feature(enable = "ssse3")]
    fn block_words(bytes: &[u8; 16]) -> __m128i {
        let reverse = _mm_set_epi8(12, 13, 14, 15, 8, 9, 10, 11, 4, 5, 6, 7, 0, 1, 2, 3);
        let (words, _) = bytes.as_chunks::<4>();
        let read = |i: usize| u32::from_le_bytes(words[i]);
        _mm_shuffle_epi8(four(&[read(0), read(1), read(2), read(3)]), reverse)
    }

    /// SHA-224 and SHA-256 with `sha256rnds2`, which makes two rounds, and
    /// `sha256msg1` and `sha256msg2`, which extend the schedule by four words
    /// (FIPS 180-4 §6.2.2). The state is held as the lanes F E B A and H G D C,
    /// the order the round instruction takes.
    #[target_feature(enable = "sha,sse4.1,ssse3")]
    pub(super) fn sha256_kernel(state: &mut [u32; 8], whole: &[u8], tail: &[u8]) {
        let [a, b, c, d, e, f, g, h] = *state;
        let mut abef = four(&[f, e, b, a]);
        let mut cdgh = four(&[h, g, d, c]);
        for input in [whole, tail] {
            for block in input.as_chunks::<64>().0 {
                let (before_abef, before_cdgh) = (abef, cdgh);
                let (quarters, _) = block.as_chunks::<16>();
                let mut w0 = block_words(&quarters[0]);
                let mut w1 = block_words(&quarters[1]);
                let mut w2 = block_words(&quarters[2]);
                let mut w3 = block_words(&quarters[3]);
                macro_rules! rounds {
                    ($t:literal, $w:ident) => {
                        let constants = four(&[K32[$t], K32[$t + 1], K32[$t + 2], K32[$t + 3]]);
                        let sum = _mm_add_epi32($w, constants);
                        cdgh = _mm_sha256rnds2_epu32(cdgh, abef, sum);
                        abef = _mm_sha256rnds2_epu32(abef, cdgh, _mm_shuffle_epi32::<0x0e>(sum));
                    };
                }
                macro_rules! extend {
                    ($t:literal, $first:ident, $second:ident, $third:ident, $fourth:ident) => {
                        // The words seven back span the last two old groups.
                        let seven_back = _mm_alignr_epi8::<4>($fourth, $third);
                        let low = _mm_sha256msg1_epu32($first, $second);
                        $first = _mm_sha256msg2_epu32(_mm_add_epi32(low, seven_back), $fourth);
                        rounds!($t, $first);
                    };
                }
                rounds!(0, w0);
                rounds!(4, w1);
                rounds!(8, w2);
                rounds!(12, w3);
                extend!(16, w0, w1, w2, w3);
                extend!(20, w1, w2, w3, w0);
                extend!(24, w2, w3, w0, w1);
                extend!(28, w3, w0, w1, w2);
                extend!(32, w0, w1, w2, w3);
                extend!(36, w1, w2, w3, w0);
                extend!(40, w2, w3, w0, w1);
                extend!(44, w3, w0, w1, w2);
                extend!(48, w0, w1, w2, w3);
                extend!(52, w1, w2, w3, w0);
                extend!(56, w2, w3, w0, w1);
                extend!(60, w3, w0, w1, w2);
                abef = _mm_add_epi32(abef, before_abef);
                cdgh = _mm_add_epi32(cdgh, before_cdgh);
            }
        }
        *state = [
            _mm_extract_epi32::<3>(abef),
            _mm_extract_epi32::<2>(abef),
            _mm_extract_epi32::<3>(cdgh),
            _mm_extract_epi32::<2>(cdgh),
            _mm_extract_epi32::<1>(abef),
            _mm_extract_epi32::<0>(abef),
            _mm_extract_epi32::<1>(cdgh),
            _mm_extract_epi32::<0>(cdgh),
        ]
        .map(i32::cast_unsigned);
    }

    /// Two words as a vector, word `i` in lane `i`.
    #[inline]
    #[target_feature(enable = "sse2")]
    fn two(words: &[u64; 2]) -> __m128i {
        let [low, high] = words.map(u64::cast_signed);
        _mm_set_epi64x(high, low)
    }

    /// SHA-384 and SHA-512 with two words of the schedule in each vector and
    /// rounds on the general registers (FIPS 180-4 §6.4.2). The words that the
    /// large rotations of a pair read precede that pair, so its two words do
    /// not depend on each other.
    #[target_feature(enable = "avx512f,avx512vl,bmi2")]
    pub(super) fn sha512_kernel(state: &mut [u64; 8], whole: &[u8], tail: &[u8]) {
        let reverse = _mm_set_epi8(8, 9, 10, 11, 12, 13, 14, 15, 0, 1, 2, 3, 4, 5, 6, 7);
        for input in [whole, tail] {
            for block in input.as_chunks::<128>().0 {
                let mut w = [_mm_setzero_si128(); 8];
                let (words, _) = block.as_chunks::<8>();
                let (pairs, _) = words.as_chunks::<2>();
                for (pair, bytes) in w.iter_mut().zip(pairs) {
                    *pair = _mm_shuffle_epi8(two(&bytes.map(u64::from_le_bytes)), reverse);
                }
                let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
                macro_rules! round {
                    ($a:ident $b:ident $c:ident $d:ident $e:ident $f:ident $g:ident $h:ident,
                     $sum:expr) => {
                        let high = $e.rotate_right(14) ^ $e.rotate_right(18) ^ $e.rotate_right(41);
                        let low = $a.rotate_right(28) ^ $a.rotate_right(34) ^ $a.rotate_right(39);
                        let first = $h
                            .wrapping_add(high)
                            .wrapping_add($g ^ ($e & ($f ^ $g)))
                            .wrapping_add($sum.cast_unsigned());
                        $d = $d.wrapping_add(first);
                        $h = first
                            .wrapping_add(low)
                            .wrapping_add($b ^ (($a ^ $b) & ($b ^ $c)));
                    };
                }
                macro_rules! pair {
                    ($constants:ident, $i:expr, $a:ident $b:ident $c:ident $d:ident
                     $e:ident $f:ident $g:ident $h:ident) => {
                        let sum = _mm_add_epi64(w[$i], two(&$constants[$i]));
                        round!($a $b $c $d $e $f $g $h, _mm_cvtsi128_si64(sum));
                        round!($h $a $b $c $d $e $f $g, _mm_extract_epi64::<1>(sum));
                    };
                }
                macro_rules! extend {
                    ($i:expr) => {
                        let last = w[($i + 7) & 7];
                        let next = _mm_alignr_epi8::<8>(w[($i + 1) & 7], w[$i]);
                        let seven_back = _mm_alignr_epi8::<8>(w[($i + 5) & 7], w[($i + 4) & 7]);
                        let low = _mm_ternarylogic_epi64::<0x96>(
                            _mm_ror_epi64::<1>(next),
                            _mm_ror_epi64::<8>(next),
                            _mm_srli_epi64::<7>(next),
                        );
                        let high = _mm_ternarylogic_epi64::<0x96>(
                            _mm_ror_epi64::<19>(last),
                            _mm_ror_epi64::<61>(last),
                            _mm_srli_epi64::<6>(last),
                        );
                        w[$i] = _mm_add_epi64(
                            _mm_add_epi64(w[$i], low),
                            _mm_add_epi64(seven_back, high),
                        );
                    };
                }
                for (group, constants) in K64.as_chunks::<16>().0.iter().enumerate() {
                    let (constants, _) = constants.as_chunks::<2>();
                    macro_rules! turn {
                        ($i:literal, $($names:ident)+) => {
                            if group > 0 {
                                extend!($i);
                            }
                            pair!(constants, $i, $($names)+);
                        };
                    }
                    turn!(0, a b c d e f g h);
                    turn!(1, g h a b c d e f);
                    turn!(2, e f g h a b c d);
                    turn!(3, c d e f g h a b);
                    turn!(4, a b c d e f g h);
                    turn!(5, g h a b c d e f);
                    turn!(6, e f g h a b c d);
                    turn!(7, c d e f g h a b);
                }
                for (word, add) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
                    *word = word.wrapping_add(add);
                }
            }
        }
    }

    /// Four words as a vector, word `i` in lane `i`.
    #[inline]
    #[target_feature(enable = "avx2")]
    fn four_wide(words: &[u64; 4]) -> __m256i {
        let [a, b, c, d] = words.map(u64::cast_signed);
        _mm256_set_epi64x(d, c, b, a)
    }

    /// SHA-384 and SHA-512 with `vsha512rnds2`, which makes two rounds, and
    /// `vsha512msg1` and `vsha512msg2`, which extend the schedule by four words
    /// (FIPS 180-4 §6.4.2). The state is held as the lanes F E B A and H G D C,
    /// the order the round instruction takes.
    #[target_feature(enable = "sha512,avx2")]
    pub(super) fn sha512_rounds_kernel(state: &mut [u64; 8], whole: &[u8], tail: &[u8]) {
        let reverse = _mm256_broadcastsi128_si256(_mm_set_epi8(
            8, 9, 10, 11, 12, 13, 14, 15, 0, 1, 2, 3, 4, 5, 6, 7,
        ));
        let [a, b, c, d, e, f, g, h] = *state;
        let mut abef = four_wide(&[f, e, b, a]);
        let mut cdgh = four_wide(&[h, g, d, c]);
        for input in [whole, tail] {
            for block in input.as_chunks::<128>().0 {
                let (before_abef, before_cdgh) = (abef, cdgh);
                let mut w = [_mm256_setzero_si256(); 4];
                let (words, _) = block.as_chunks::<8>();
                let (quarters, _) = words.as_chunks::<4>();
                for (quarter, bytes) in w.iter_mut().zip(quarters) {
                    let raw = four_wide(&bytes.map(u64::from_le_bytes));
                    *quarter = _mm256_shuffle_epi8(raw, reverse);
                }
                for (group, constants) in K64.as_chunks::<16>().0.iter().enumerate() {
                    let (constants, _) = constants.as_chunks::<4>();
                    macro_rules! rounds {
                        ($i:literal) => {
                            if group > 0 {
                                let next = _mm256_castsi256_si128(w[($i + 1) & 3]);
                                let (two_back, last) = (w[($i + 2) & 3], w[($i + 3) & 3]);
                                // The words seven back span the last two old groups.
                                let across = _mm256_permute2x128_si256::<0x21>(two_back, last);
                                let seven_back = _mm256_alignr_epi8::<8>(across, two_back);
                                let low = _mm256_sha512msg1_epi64(w[$i], next);
                                w[$i] = _mm256_sha512msg2_epi64(
                                    _mm256_add_epi64(low, seven_back),
                                    last,
                                );
                            }
                            let sum = _mm256_add_epi64(w[$i], four_wide(&constants[$i]));
                            let early = _mm256_castsi256_si128(sum);
                            let late = _mm256_extracti128_si256::<1>(sum);
                            cdgh = _mm256_sha512rnds2_epi64(cdgh, abef, early);
                            abef = _mm256_sha512rnds2_epi64(abef, cdgh, late);
                        };
                    }
                    rounds!(0);
                    rounds!(1);
                    rounds!(2);
                    rounds!(3);
                }
                abef = _mm256_add_epi64(abef, before_abef);
                cdgh = _mm256_add_epi64(cdgh, before_cdgh);
            }
        }
        *state = [
            _mm256_extract_epi64::<3>(abef),
            _mm256_extract_epi64::<2>(abef),
            _mm256_extract_epi64::<3>(cdgh),
            _mm256_extract_epi64::<2>(cdgh),
            _mm256_extract_epi64::<1>(abef),
            _mm256_extract_epi64::<0>(abef),
            _mm256_extract_epi64::<1>(cdgh),
            _mm256_extract_epi64::<0>(cdgh),
        ]
        .map(i64::cast_unsigned);
    }

    /// Exchanges the rows and columns of a square of words: word `j` of result
    /// `i` is word `i` of row `j`.
    #[inline]
    #[target_feature(enable = "avx512f")]
    fn transpose(rows: &[__m512i; LANES]) -> [__m512i; LANES] {
        let mut fours = [_mm512_setzero_si512(); LANES];
        let (to, _) = fours.as_chunks_mut::<4>();
        for (from, to) in rows.as_chunks::<4>().0.iter().zip(to) {
            let low = _mm512_unpacklo_epi32(from[0], from[1]);
            let high = _mm512_unpackhi_epi32(from[0], from[1]);
            let next_low = _mm512_unpacklo_epi32(from[2], from[3]);
            let next_high = _mm512_unpackhi_epi32(from[2], from[3]);
            *to = [
                _mm512_unpacklo_epi64(low, next_low),
                _mm512_unpackhi_epi64(low, next_low),
                _mm512_unpacklo_epi64(high, next_high),
                _mm512_unpackhi_epi64(high, next_high),
            ];
        }
        let mut columns = [_mm512_setzero_si512(); LANES];
        for i in 0..4 {
            let even = _mm512_shuffle_i32x4::<0x88>(fours[i], fours[i + 4]);
            let odd = _mm512_shuffle_i32x4::<0xdd>(fours[i], fours[i + 4]);
            let next_even = _mm512_shuffle_i32x4::<0x88>(fours[i + 8], fours[i + 12]);
            let next_odd = _mm512_shuffle_i32x4::<0xdd>(fours[i + 8], fours[i + 12]);
            columns[i] = _mm512_shuffle_i32x4::<0x88>(even, next_even);
            columns[i + 4] = _mm512_shuffle_i32x4::<0x88>(odd, next_odd);
            columns[i + 8] = _mm512_shuffle_i32x4::<0xdd>(even, next_even);
            columns[i + 12] = _mm512_shuffle_i32x4::<0xdd>(odd, next_odd);
        }
        columns
    }

    /// Reverses the bytes of each word.
    #[inline]
    #[target_feature(enable = "avx512f,avx512bw")]
    fn swap(words: __m512i) -> __m512i {
        let order = _mm_set_epi8(12, 13, 14, 15, 8, 9, 10, 11, 4, 5, 6, 7, 0, 1, 2, 3);
        _mm512_shuffle_epi8(words, _mm512_broadcast_i32x4(order))
    }

    /// The words of one block of every message: word `i` of each in vector `i`.
    #[inline]
    #[target_feature(enable = "avx512f,avx512bw")]
    fn block_columns(lanes: &Lanes, block: usize) -> [__m512i; LANES] {
        let mut rows = [_mm512_setzero_si512(); LANES];
        let (messages, _) = lanes.as_chunks::<LANE_LEN>();
        for (row, message) in rows.iter_mut().zip(messages) {
            let (words, _) = message.as_chunks::<64>().0[block].as_chunks::<8>();
            let read = |i: usize| i64::from_le_bytes(words[i]);
            let raw = _mm512_set_epi64(
                read(7),
                read(6),
                read(5),
                read(4),
                read(3),
                read(2),
                read(1),
                read(0),
            );
            *row = swap(raw);
        }
        transpose(&rows)
    }

    /// The digests of the states in the lanes.
    #[inline]
    #[target_feature(enable = "avx512f,avx512bw")]
    fn lane_digests(state: &[__m512i; 8]) -> Digests {
        // The eight words of a digest are the first half of a column.
        let mut words = [_mm512_setzero_si512(); LANES];
        for (row, word) in words.iter_mut().zip(state) {
            *row = swap(*word);
        }
        let mut digests = [[0; 32]; LANES];
        for (digest, column) in digests.iter_mut().zip(transpose(&words)) {
            let column = _mm512_castsi512_si256(column);
            let (parts, _) = digest.as_chunks_mut::<8>();
            parts[0] = _mm256_extract_epi64::<0>(column).to_le_bytes();
            parts[1] = _mm256_extract_epi64::<1>(column).to_le_bytes();
            parts[2] = _mm256_extract_epi64::<2>(column).to_le_bytes();
            parts[3] = _mm256_extract_epi64::<3>(column).to_le_bytes();
        }
        digests
    }

    /// The two small sigma functions of the schedule, added.
    #[inline]
    #[target_feature(enable = "avx512f")]
    fn small_sums(next: __m512i, two_back: __m512i) -> __m512i {
        let low = _mm512_ternarylogic_epi32::<0x96>(
            _mm512_ror_epi32::<7>(next),
            _mm512_ror_epi32::<18>(next),
            _mm512_srli_epi32::<3>(next),
        );
        let high = _mm512_ternarylogic_epi32::<0x96>(
            _mm512_ror_epi32::<17>(two_back),
            _mm512_ror_epi32::<19>(two_back),
            _mm512_srli_epi32::<10>(two_back),
        );
        _mm512_add_epi32(low, high)
    }

    /// SHA-256 of up to sixteen padded messages, one in each lane of the
    /// vectors (FIPS 180-4 §6.2.2). A message with fewer blocks than the
    /// longest keeps its state once its blocks end.
    #[target_feature(enable = "avx512f,avx512bw")]
    pub(super) fn sha256_lanes(lanes: &Lanes, blocks: &[u8; LANES]) -> Digests {
        let mut state = IV256.map(|word| _mm512_set1_epi32(word.cast_signed()));
        let longest = blocks.iter().copied().max().unwrap_or(0);
        for block in 0..longest {
            let mut w = block_columns(lanes, usize::from(block));
            let active = blocks
                .iter()
                .enumerate()
                .fold(0_u16, |mask, (lane, &used)| {
                    mask | u16::from(used > block) << lane
                });
            let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
            macro_rules! round {
                ($a:ident $b:ident $c:ident $d:ident $e:ident $f:ident $g:ident $h:ident,
                 $i:expr, $constants:ident) => {
                    let choose = _mm512_ternarylogic_epi32::<0xca>($e, $f, $g);
                    let majority = _mm512_ternarylogic_epi32::<0xe8>($a, $b, $c);
                    let high = _mm512_ternarylogic_epi32::<0x96>(
                        _mm512_ror_epi32::<6>($e),
                        _mm512_ror_epi32::<11>($e),
                        _mm512_ror_epi32::<25>($e),
                    );
                    let low = _mm512_ternarylogic_epi32::<0x96>(
                        _mm512_ror_epi32::<2>($a),
                        _mm512_ror_epi32::<13>($a),
                        _mm512_ror_epi32::<22>($a),
                    );
                    let constant = _mm512_set1_epi32($constants[$i].cast_signed());
                    let first = _mm512_add_epi32(
                        _mm512_add_epi32(_mm512_add_epi32($h, high), choose),
                        _mm512_add_epi32(w[$i], constant),
                    );
                    $d = _mm512_add_epi32($d, first);
                    $h = _mm512_add_epi32(first, _mm512_add_epi32(low, majority));
                };
            }
            for (group, constants) in K32.as_chunks::<16>().0.iter().enumerate() {
                macro_rules! turn {
                    ($i:expr, $($names:ident)+) => {
                        if group > 0 {
                            let (next, two_back) = (w[($i + 1) & 15], w[($i + 14) & 15]);
                            let old = _mm512_add_epi32(w[$i], w[($i + 9) & 15]);
                            w[$i] = _mm512_add_epi32(old, small_sums(next, two_back));
                        }
                        round!($($names)+, $i, constants);
                    };
                }
                turn!(0, a b c d e f g h);
                turn!(1, h a b c d e f g);
                turn!(2, g h a b c d e f);
                turn!(3, f g h a b c d e);
                turn!(4, e f g h a b c d);
                turn!(5, d e f g h a b c);
                turn!(6, c d e f g h a b);
                turn!(7, b c d e f g h a);
                turn!(8, a b c d e f g h);
                turn!(9, h a b c d e f g);
                turn!(10, g h a b c d e f);
                turn!(11, f g h a b c d e);
                turn!(12, e f g h a b c d);
                turn!(13, d e f g h a b c);
                turn!(14, c d e f g h a b);
                turn!(15, b c d e f g h a);
            }
            for (word, add) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
                *word = _mm512_mask_add_epi32(*word, active, *word, add);
            }
        }
        lane_digests(&state)
    }
}

/// The SHA2 and SHA512 extensions.
#[cfg(all(target_arch = "aarch64", target_endian = "little"))]
#[expect(
    clippy::many_single_char_names,
    reason = "the working variables have the names of FIPS 180-4"
)]
mod aarch64 {
    use core::arch::aarch64::{
        uint32x4_t, uint64x2_t, vaddq_u32, vaddq_u64, vdupq_n_u64, vextq_u64, vgetq_lane_u32,
        vgetq_lane_u64, vreinterpretq_u8_u64, vreinterpretq_u32_u8, vreinterpretq_u32_u64,
        vreinterpretq_u64_u8, vrev32q_u8, vrev64q_u8, vsetq_lane_u64, vsha256h2q_u32,
        vsha256hq_u32, vsha256su0q_u32, vsha256su1q_u32, vsha512h2q_u64, vsha512hq_u64,
        vsha512su0q_u64, vsha512su1q_u64,
    };

    use crate::portable::{K32, K64};

    /// Two words as a vector, word `i` in lane `i`.
    #[inline]
    #[target_feature(enable = "neon")]
    fn two(words: &[u64; 2]) -> uint64x2_t {
        vsetq_lane_u64::<1>(words[1], vdupq_n_u64(words[0]))
    }

    /// Four words as a vector, word `i` in lane `i`.
    #[inline]
    #[target_feature(enable = "neon")]
    fn four(words: &[u32; 4]) -> uint32x4_t {
        let [a, b, c, d] = words.map(u64::from);
        vreinterpretq_u32_u64(two(&[a | b << 32, c | d << 32]))
    }

    /// SHA-224 and SHA-256 with `sha256h` and `sha256h2`, which make four
    /// rounds, and `sha256su0` and `sha256su1`, which extend the schedule by
    /// four words (FIPS 180-4 §6.2.2).
    #[target_feature(enable = "sha2,neon")]
    pub(super) fn sha256_kernel(state: &mut [u32; 8], whole: &[u8], tail: &[u8]) {
        let [a, b, c, d, e, f, g, h] = *state;
        let mut abcd = four(&[a, b, c, d]);
        let mut efgh = four(&[e, f, g, h]);
        for input in [whole, tail] {
            for block in input.as_chunks::<64>().0 {
                let before = (abcd, efgh);
                let mut w = [vreinterpretq_u32_u64(vdupq_n_u64(0)); 4];
                let (words, _) = block.as_chunks::<8>();
                let (quarters, _) = words.as_chunks::<2>();
                for (quarter, bytes) in w.iter_mut().zip(quarters) {
                    let raw = vreinterpretq_u8_u64(two(&bytes.map(u64::from_le_bytes)));
                    *quarter = vreinterpretq_u32_u8(vrev32q_u8(raw));
                }
                for (group, constants) in K32.as_chunks::<16>().0.iter().enumerate() {
                    let (constants, _) = constants.as_chunks::<4>();
                    macro_rules! rounds {
                        ($i:literal) => {
                            if group > 0 {
                                let low = vsha256su0q_u32(w[$i], w[($i + 1) & 3]);
                                w[$i] = vsha256su1q_u32(low, w[($i + 2) & 3], w[($i + 3) & 3]);
                            }
                            let sum = vaddq_u32(w[$i], four(&constants[$i]));
                            (abcd, efgh) = (
                                vsha256hq_u32(abcd, efgh, sum),
                                vsha256h2q_u32(efgh, abcd, sum),
                            );
                        };
                    }
                    rounds!(0);
                    rounds!(1);
                    rounds!(2);
                    rounds!(3);
                }
                abcd = vaddq_u32(abcd, before.0);
                efgh = vaddq_u32(efgh, before.1);
            }
        }
        *state = [
            vgetq_lane_u32::<0>(abcd),
            vgetq_lane_u32::<1>(abcd),
            vgetq_lane_u32::<2>(abcd),
            vgetq_lane_u32::<3>(abcd),
            vgetq_lane_u32::<0>(efgh),
            vgetq_lane_u32::<1>(efgh),
            vgetq_lane_u32::<2>(efgh),
            vgetq_lane_u32::<3>(efgh),
        ];
    }

    /// SHA-384 and SHA-512 with `sha512h` and `sha512h2`, which make two
    /// rounds, and `sha512su0` and `sha512su1`, which extend the schedule by
    /// two words (FIPS 180-4 §6.4.2).
    #[target_feature(enable = "sha3,neon")]
    pub(super) fn sha512_kernel(state: &mut [u64; 8], whole: &[u8], tail: &[u8]) {
        let [a, b, c, d, e, f, g, h] = *state;
        let mut registers = [two(&[a, b]), two(&[c, d]), two(&[e, f]), two(&[g, h])];
        for input in [whole, tail] {
            for block in input.as_chunks::<128>().0 {
                let mut w = [vdupq_n_u64(0); 8];
                let (words, _) = block.as_chunks::<8>();
                let (pairs, _) = words.as_chunks::<2>();
                for (pair, bytes) in w.iter_mut().zip(pairs) {
                    let raw = vreinterpretq_u8_u64(two(&bytes.map(u64::from_le_bytes)));
                    *pair = vreinterpretq_u64_u8(vrev64q_u8(raw));
                }
                let [mut ab, mut cd, mut ef, mut gh] = registers;
                for (group, constants) in K64.as_chunks::<16>().0.iter().enumerate() {
                    let (constants, _) = constants.as_chunks::<2>();
                    macro_rules! rounds {
                        ($i:literal) => {
                            if group > 0 {
                                let seven_back = vextq_u64::<1>(w[($i + 4) & 7], w[($i + 5) & 7]);
                                let low = vsha512su0q_u64(w[$i], w[($i + 1) & 7]);
                                w[$i] = vsha512su1q_u64(low, w[($i + 7) & 7], seven_back);
                            }
                            // The first of two rounds reads the upper lanes, so
                            // the sums change places to meet H.
                            let sum = vaddq_u64(w[$i], two(&constants[$i]));
                            let sum = vaddq_u64(gh, vextq_u64::<1>(sum, sum));
                            let first =
                                vsha512hq_u64(sum, vextq_u64::<1>(ef, gh), vextq_u64::<1>(cd, ef));
                            (ab, cd, ef, gh) =
                                (vsha512h2q_u64(first, cd, ab), ab, vaddq_u64(cd, first), ef);
                        };
                    }
                    rounds!(0);
                    rounds!(1);
                    rounds!(2);
                    rounds!(3);
                    rounds!(4);
                    rounds!(5);
                    rounds!(6);
                    rounds!(7);
                }
                for (register, add) in registers.iter_mut().zip([ab, cd, ef, gh]) {
                    *register = vaddq_u64(*register, add);
                }
            }
        }
        let (pairs, _) = state.as_chunks_mut::<2>();
        for (pair, register) in pairs.iter_mut().zip(registers) {
            *pair = [vgetq_lane_u64::<0>(register), vgetq_lane_u64::<1>(register)];
        }
    }
}
