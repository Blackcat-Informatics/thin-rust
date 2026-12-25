// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The processor-specific register updates: the only code in the crate allowed
//! `unsafe`.
//!
//! A hardware kernel is a safe `#[target_feature]` function behind a wrapper
//! that [`updater`] hands out only once the processor is known to have the
//! features. The call in each wrapper is the only unsafe code. A WebAssembly
//! build has no kernel and no unsafe code.
//!
//! Vectors are loaded through integers, which the compiler joins into whole
//! loads, so no kernel needs a pointer.

use crate::{Crc32Backend, portable};

/// Advances a raw register, neither initialised nor complemented here, over
/// any number of bytes.
pub(crate) type Crc32Update = fn(u32, &[u8]) -> u32;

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

/// The register update of `backend`, if this build and processor can run it.
#[inline]
pub(crate) fn updater(backend: Crc32Backend) -> Option<Crc32Update> {
    match backend {
        Crc32Backend::Portable => Some(portable::update),
        #[cfg(target_arch = "x86_64")]
        Crc32Backend::X86Avx512Vpclmulqdq => {
            has!(is_x86_feature_detected: "avx512f" "vpclmulqdq" "pclmulqdq" "sse4.1")
                .then_some(wide_detected as Crc32Update)
        }
        #[cfg(target_arch = "x86_64")]
        Crc32Backend::X86Pclmulqdq => {
            has!(is_x86_feature_detected: "pclmulqdq" "sse4.1").then_some(detected as Crc32Update)
        }
        #[cfg(all(target_arch = "aarch64", target_endian = "little"))]
        Crc32Backend::Aarch64Crc32 => {
            has!(is_aarch64_feature_detected: "crc").then_some(detected as Crc32Update)
        }
        #[cfg(all(target_arch = "aarch64", target_endian = "little"))]
        Crc32Backend::Aarch64Pmull => has!(is_aarch64_feature_detected: "neon" "aes" "crc")
            .then_some(wide_detected as Crc32Update),
        // A path of another target.
        _ => None,
    }
}

/// The safe entry to the kernel of this processor family that needs the fewest
/// features.
#[cfg(any(
    target_arch = "x86_64",
    all(target_arch = "aarch64", target_endian = "little")
))]
fn detected(register: u32, data: &[u8]) -> u32 {
    #[cfg(target_arch = "aarch64")]
    use aarch64::crc_kernel as kernel;
    #[cfg(target_arch = "x86_64")]
    use x86_64::fold_kernel as kernel;

    // SAFETY: the kernel needs only the processor features it is compiled
    // for. This function escapes only through `updater`, which hands it out
    // once `has!` has established them: `pclmulqdq` and `sse4.1` on x86-64,
    // `crc` on 64-bit Arm.
    unsafe { kernel(register, data) }
}

/// The safe entry to the kernel that needs more: the one on 512-bit vectors on
/// x86-64, the folding one on 64-bit Arm.
#[cfg(any(
    target_arch = "x86_64",
    all(target_arch = "aarch64", target_endian = "little")
))]
fn wide_detected(register: u32, data: &[u8]) -> u32 {
    #[cfg(target_arch = "aarch64")]
    use aarch64::fold_kernel as kernel;
    #[cfg(target_arch = "x86_64")]
    use x86_64::wide_kernel as kernel;

    // SAFETY: the kernel needs only the processor features it is compiled
    // for. This function escapes only through `updater`, which hands it out
    // once `has!` has established them: `avx512f`, `vpclmulqdq`, `pclmulqdq`
    // and `sse4.1` on x86-64, `neon`, `aes` and `crc` on 64-bit Arm.
    unsafe { kernel(register, data) }
}

/// `pclmulqdq` and `vpclmulqdq` folding.
#[cfg(target_arch = "x86_64")]
mod x86_64 {
    use core::arch::x86_64::{
        __m128i, __m512i, _mm_blendv_epi8, _mm_clmulepi64_si128, _mm_cvtsi32_si128,
        _mm_cvtsi64_si128, _mm_cvtsi128_si64, _mm_extract_epi64, _mm_set_epi64x, _mm_setzero_si128,
        _mm_shuffle_epi8, _mm_srli_si128, _mm_unpackhi_epi64, _mm_xor_si128,
        _mm512_broadcast_i32x4, _mm512_clmulepi64_epi128, _mm512_extracti32x4_epi32,
        _mm512_set_epi64, _mm512_ternarylogic_epi64, _mm512_xor_si512, _mm512_zextsi128_si512,
    };

    use crate::fold::reduction::{DIVISOR, QUOTIENT, TO_64, TO_96};
    use crate::fold::{BY_128, BY_512, BY_2048};
    use crate::portable;

    /// Sixteen bytes as a vector, byte `i` in lane `i`.
    #[inline]
    #[target_feature(enable = "sse2")]
    fn load(bytes: &[u8; 16]) -> __m128i {
        let (halves, _) = bytes.as_chunks::<8>();
        _mm_set_epi64x(i64::from_le_bytes(halves[1]), i64::from_le_bytes(halves[0]))
    }

    /// The operands of a fold as a vector, the one for the low quadword first.
    #[inline]
    #[target_feature(enable = "sse2")]
    fn operands([low, high]: [u64; 2]) -> __m128i {
        _mm_set_epi64x(high.cast_signed(), low.cast_signed())
    }

    /// `acc` folded forward by the distance `k` encodes and added to `next`:
    /// its low quadword times the low one of `k`, plus its high quadword times
    /// the high one of `k`.
    #[inline]
    #[target_feature(enable = "pclmulqdq")]
    fn fold(acc: __m128i, k: __m128i, next: __m128i) -> __m128i {
        let low = _mm_clmulepi64_si128::<0x00>(acc, k);
        let high = _mm_clmulepi64_si128::<0x11>(acc, k);
        _mm_xor_si128(_mm_xor_si128(low, high), next)
    }

    /// Folds `data` down to a 128-bit accumulator, 64 bytes at a time, and
    /// reduces it. An input below 16 bytes takes the tables alone.
    #[target_feature(enable = "pclmulqdq,sse4.1")]
    pub(super) fn fold_kernel(register: u32, data: &[u8]) -> u32 {
        let (chunks, _) = data.as_chunks::<16>();
        // The register enters as the first 32 message bits.
        let start = _mm_cvtsi32_si128(register.cast_signed());
        let Some((first, mut rest)) = chunks.split_first_chunk::<4>() else {
            let Some((first, rest)) = chunks.split_first() else {
                return portable::update(register, data);
            };
            return finish(_mm_xor_si128(load(first), start), rest, data);
        };
        let by_512 = operands(BY_512);
        let mut acc = [
            _mm_xor_si128(load(&first[0]), start),
            load(&first[1]),
            load(&first[2]),
            load(&first[3]),
        ];
        while let Some((group, after)) = rest.split_first_chunk::<4>() {
            for (lane, chunk) in acc.iter_mut().zip(group) {
                *lane = fold(*lane, by_512, load(chunk));
            }
            rest = after;
        }
        finish(join(acc), rest, data)
    }

    /// Four accumulators of 16 bytes, in message order, as one.
    #[inline]
    #[target_feature(enable = "pclmulqdq")]
    fn join([first, others @ ..]: [__m128i; 4]) -> __m128i {
        let by_128 = operands(BY_128);
        let mut single = first;
        for lane in others {
            single = fold(single, by_128, lane);
        }
        single
    }

    /// For each count of 1 to 15 last bytes, two shuffles stand here: the 16
    /// bytes from that count on move the head of an accumulator to the end of a
    /// vector, and those 16 further on move the rest of it to the front. An
    /// index above 127 gives a zero.
    const SHIFTS: [u8; 48] = {
        let mut shifts = [0x80; 48];
        let mut index = 0;
        while index < 16 {
            shifts[16 + index as usize] = index;
            index += 1;
        }
        shifts
    };

    /// The register after an accumulator, the whole chunks that follow it and
    /// the bytes after them, which are the last ones of `data`.
    #[inline]
    #[target_feature(enable = "pclmulqdq,ssse3,sse4.1")]
    fn finish(mut acc: __m128i, chunks: &[[u8; 16]], data: &[u8]) -> u32 {
        let by_128 = operands(BY_128);
        for chunk in chunks {
            acc = fold(acc, by_128, load(chunk));
        }
        let count = data.len() % 16;
        if count > 0 {
            let (Some(last), Some(to_end), Some(to_front)) = (
                data.last_chunk(),
                SHIFTS[count..].first_chunk(),
                SHIFTS[count + 16..].first_chunk(),
            ) else {
                unreachable!("an accumulator holds 16 bytes of the data")
            };
            // The accumulator and the last bytes are 16 + `count` bytes. Their
            // first `count` fold over the 16 that end the message.
            let to_front = load(to_front);
            let head = _mm_shuffle_epi8(acc, load(to_end));
            let rest = _mm_blendv_epi8(_mm_shuffle_epi8(acc, to_front), load(last), to_front);
            acc = fold(head, by_128, rest);
        }
        reduce(acc)
    }

    /// `F·x^32 mod P` for the 128-bit accumulator `F`, as a CRC register.
    #[inline]
    #[target_feature(enable = "pclmulqdq,sse4.1")]
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the remainder has degree below 32"
    )]
    fn reduce(acc: __m128i) -> u32 {
        // F·x^32 = H·x^96 + L·x^32: fold H by x^95 mod P (the product lands at
        // chunk bits 32..128) and add L shifted down 32 chunk bits.
        let to_96 = _mm_cvtsi64_si128(TO_96.cast_signed());
        let high_shifted = _mm_srli_si128::<4>(_mm_unpackhi_epi64(_mm_setzero_si128(), acc));
        let g = _mm_xor_si128(_mm_clmulepi64_si128::<0x00>(acc, to_96), high_shifted);
        // G's top 32 coefficients sit in chunk bits 32..64: fold them by
        // x^63 mod P into the high quadword, leaving R of degree below 64.
        let to_64 = _mm_cvtsi64_si128(TO_64.cast_signed());
        let r = _mm_xor_si128(_mm_clmulepi64_si128::<0x00>(g, to_64), g);
        let r = _mm_extract_epi64::<1>(r).cast_unsigned();
        // Barrett: q = floor(floor(R / x^32)·μ / x^32), then R − q·P.
        let barrett = operands([QUOTIENT, DIVISOR]);
        let r_high = _mm_cvtsi64_si128((r & 0xFFFF_FFFF).cast_signed());
        let q = _mm_cvtsi128_si64(_mm_clmulepi64_si128::<0x00>(r_high, barrett));
        let q = (q.cast_unsigned() >> 31) & 0xFFFF_FFFF;
        let qp = _mm_clmulepi64_si128::<0x10>(_mm_cvtsi64_si128(q.cast_signed()), barrett);
        let qp_low = (_mm_cvtsi128_si64(qp).cast_unsigned() >> 63)
            | (_mm_extract_epi64::<1>(qp).cast_unsigned() << 1);
        ((r >> 32) ^ qp_low) as u32
    }

    /// Sixty-four bytes as a vector, byte `i` in lane `i`.
    #[inline]
    #[target_feature(enable = "avx512f")]
    fn load_wide(bytes: &[u8; 64]) -> __m512i {
        let (words, _) = bytes.as_chunks::<8>();
        let word = |at: usize| i64::from_le_bytes(words[at]);
        _mm512_set_epi64(
            word(7),
            word(6),
            word(5),
            word(4),
            word(3),
            word(2),
            word(1),
            word(0),
        )
    }

    /// [`fold`] in each of the four 128-bit lanes.
    #[inline]
    #[target_feature(enable = "avx512f,vpclmulqdq")]
    fn fold_wide(acc: __m512i, k: __m512i, next: __m512i) -> __m512i {
        let low = _mm512_clmulepi64_epi128::<0x00>(acc, k);
        let high = _mm512_clmulepi64_epi128::<0x11>(acc, k);
        // 0x96 is the truth table of the XOR of three bits.
        _mm512_ternarylogic_epi64::<0x96>(low, high, next)
    }

    /// The steps of [`fold_kernel`] in four vectors of 64 bytes, then in one for
    /// each remaining 64 bytes. An input below 256 bytes begins with one, and an
    /// input below 128 bytes goes to [`fold_kernel`].
    #[target_feature(enable = "avx512f,vpclmulqdq,pclmulqdq,sse4.1")]
    pub(super) fn wide_kernel(register: u32, data: &[u8]) -> u32 {
        let (blocks, tail) = data.as_chunks::<64>();
        let by_512 = _mm512_broadcast_i32x4(operands(BY_512));
        let start = _mm512_zextsi128_si512(_mm_cvtsi32_si128(register.cast_signed()));
        let (mut single, rest) = match blocks {
            [] | [_] => return fold_kernel(register, data),
            [first, second, third, fourth, rest @ ..] => {
                let by_2048 = _mm512_broadcast_i32x4(operands(BY_2048));
                let mut acc = [
                    _mm512_xor_si512(load_wide(first), start),
                    load_wide(second),
                    load_wide(third),
                    load_wide(fourth),
                ];
                let (groups, rest) = rest.as_chunks::<4>();
                for group in groups {
                    for (lane, block) in acc.iter_mut().zip(group) {
                        *lane = fold_wide(*lane, by_2048, load_wide(block));
                    }
                }
                let [mut single, others @ ..] = acc;
                for lane in others {
                    single = fold_wide(single, by_512, lane);
                }
                (single, rest)
            }
            [first, rest @ ..] => (_mm512_xor_si512(load_wide(first), start), rest),
        };
        for block in rest {
            single = fold_wide(single, by_512, load_wide(block));
        }
        let lanes = [
            _mm512_extracti32x4_epi32::<0>(single),
            _mm512_extracti32x4_epi32::<1>(single),
            _mm512_extracti32x4_epi32::<2>(single),
            _mm512_extracti32x4_epi32::<3>(single),
        ];
        let (chunks, _) = tail.as_chunks::<16>();
        finish(join(lanes), chunks, data)
    }
}

/// The `crc32` instructions, alone or behind `pmull` folding.
#[cfg(all(target_arch = "aarch64", target_endian = "little"))]
mod aarch64 {
    use core::arch::aarch64::{
        __crc32b, __crc32d, __crc32h, __crc32w, uint64x2_t, vdupq_n_u64, veorq_u64, vgetq_lane_u64,
        vmull_p64, vreinterpretq_u64_p128, vsetq_lane_u64,
    };

    use crate::fold::{BY_128, BY_512};

    /// The `crc32` instructions implement exactly this polynomial, reflected, on
    /// a raw register: eight bytes, little-endian, in each `crc32x`.
    #[target_feature(enable = "crc")]
    pub(super) fn crc_kernel(mut register: u32, data: &[u8]) -> u32 {
        let (words, tail) = data.as_chunks::<8>();
        for word in words {
            register = __crc32d(register, u64::from_le_bytes(*word));
        }
        // One instruction for each of the powers of two in the rest.
        let (words, tail) = tail.as_chunks::<4>();
        for word in words {
            register = __crc32w(register, u32::from_le_bytes(*word));
        }
        let (halves, tail) = tail.as_chunks::<2>();
        for half in halves {
            register = __crc32h(register, u16::from_le_bytes(*half));
        }
        for &byte in tail {
            register = __crc32b(register, byte);
        }
        register
    }

    /// Sixteen bytes as a vector, byte `i` in lane `i`.
    #[inline]
    #[target_feature(enable = "neon")]
    fn load(bytes: &[u8; 16]) -> uint64x2_t {
        let (halves, _) = bytes.as_chunks::<8>();
        vsetq_lane_u64::<1>(
            u64::from_le_bytes(halves[1]),
            vdupq_n_u64(u64::from_le_bytes(halves[0])),
        )
    }

    /// `acc` folded forward by the distance `k` encodes and added to `next`.
    #[inline]
    #[target_feature(enable = "neon,aes")]
    fn fold(acc: uint64x2_t, k: [u64; 2], next: uint64x2_t) -> uint64x2_t {
        let low = vmull_p64(vgetq_lane_u64::<0>(acc), k[0]);
        let high = vmull_p64(vgetq_lane_u64::<1>(acc), k[1]);
        let folded = veorq_u64(vreinterpretq_u64_p128(low), vreinterpretq_u64_p128(high));
        veorq_u64(folded, next)
    }

    /// The folding of the x86-64 kernel, 64 bytes at a time. The 128-bit
    /// accumulator `F` is finished by two `crc32x` from a zero register, which
    /// compute `F·x^32 mod P`. An input below 64 bytes goes to [`crc_kernel`].
    #[target_feature(enable = "neon,aes,crc")]
    pub(super) fn fold_kernel(register: u32, data: &[u8]) -> u32 {
        let (chunks, tail) = data.as_chunks::<16>();
        let Some((first, mut rest)) = chunks.split_first_chunk::<4>() else {
            return crc_kernel(register, data);
        };
        let start = vsetq_lane_u64::<0>(u64::from(register), vdupq_n_u64(0));
        let mut acc = [
            veorq_u64(load(&first[0]), start),
            load(&first[1]),
            load(&first[2]),
            load(&first[3]),
        ];
        while let Some((group, after)) = rest.split_first_chunk::<4>() {
            for (lane, chunk) in acc.iter_mut().zip(group) {
                *lane = fold(*lane, BY_512, load(chunk));
            }
            rest = after;
        }
        let mut single = acc[0];
        for lane in &acc[1..] {
            single = fold(single, BY_128, *lane);
        }
        for chunk in rest {
            single = fold(single, BY_128, load(chunk));
        }
        let reduced = __crc32d(
            __crc32d(0, vgetq_lane_u64::<0>(single)),
            vgetq_lane_u64::<1>(single),
        );
        crc_kernel(reduced, tail)
    }
}
