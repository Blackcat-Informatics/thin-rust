// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The processor-specific encoders: the only code in the crate allowed
//! `unsafe`.
//!
//! A hardware kernel is a `#[target_feature]` function behind a safe wrapper
//! that [`encoder`] hands out only once the processor is known to have the
//! feature. wasm has no run-time detection, so its kernel is compiled only
//! when `simd128` is enabled for the whole build.
//!
//! Vectors are loaded from and stored to byte arrays through integers, which
//! compiles to one unaligned load or store and needs no pointer.
//!
//! The `unsafe` here that is not a call into a kernel is in `encode_text` and
//! `encode_string`: the digits the encoder has just written are handed out as
//! text without a second pass over them to validate them as UTF-8, which
//! costs more than the vector encoding itself. A WebAssembly build makes that
//! second pass, so it contains no unsafe code.

use crate::HexBackend;
use crate::encode::{encode_bytes, encode_portable};

/// Writes the base16 encoding of the first slice into the second, which is
/// exactly twice as long: uppercase when the flag is set, lowercase otherwise.
pub(crate) type HexEncode = fn(&[u8], &mut [u8], bool);

/// Whether this processor has a feature: as the named macro of the standard
/// library detects it with the `std` feature, as the build target states
/// without it.
#[cfg(any(
    target_arch = "x86_64",
    all(target_arch = "aarch64", target_endian = "little")
))]
macro_rules! has {
    ($detected:ident, $feature:tt) => {{
        #[cfg(feature = "std")]
        let has = std::arch::$detected!($feature);
        #[cfg(not(feature = "std"))]
        let has = cfg!(target_feature = $feature);
        has
    }};
}

/// The encoder of `backend`, if this build and processor can run it.
#[inline]
pub(crate) fn encoder(backend: HexBackend) -> Option<HexEncode> {
    match backend {
        HexBackend::Portable => Some(encode_portable),
        #[cfg(target_arch = "x86_64")]
        HexBackend::X86Avx2 => {
            has!(is_x86_feature_detected, "avx2").then_some(run_detected::<true> as HexEncode)
        }
        #[cfg(target_arch = "x86_64")]
        HexBackend::X86Ssse3 => {
            has!(is_x86_feature_detected, "ssse3").then_some(run_detected::<false> as HexEncode)
        }
        #[cfg(all(target_arch = "aarch64", target_endian = "little"))]
        HexBackend::Aarch64Neon => {
            has!(is_aarch64_feature_detected, "neon").then_some(run_detected::<false> as HexEncode)
        }
        #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
        HexBackend::Wasm32Simd128 => Some(wasm32::hex_encode),
        // A path of another target.
        _ => None,
    }
}

/// The safe entry to the kernels of this processor family: the AVX2 one on
/// x86-64 when `WIDE`, the one with 16-byte vectors otherwise.
#[cfg(any(
    target_arch = "x86_64",
    all(target_arch = "aarch64", target_endian = "little")
))]
fn run_detected<const WIDE: bool>(input: &[u8], output: &mut [u8], upper: bool) {
    #[cfg(target_arch = "aarch64")]
    use aarch64::hex_kernel;
    #[cfg(target_arch = "x86_64")]
    use x86_64::hex_kernel;

    // SAFETY: a kernel needs only the processor feature it is compiled for.
    // This function escapes only through `encoder`, which hands out each form
    // once `has!` has established the feature of the kernel that form runs:
    // `avx2` for `x86_64::wide_kernel`, which is the form with `WIDE`,
    // `ssse3` for `x86_64::hex_kernel` and `neon` for `aarch64::hex_kernel`,
    // which are the forms without it.
    unsafe {
        #[cfg(target_arch = "x86_64")]
        if WIDE {
            return x86_64::wide_kernel(input, output, upper);
        }
        hex_kernel(input, output, upper);
    }
}

/// Writes the base16 rendering of `input` into `output` through the encoder's
/// length switch, uppercase when `UPPER`, and returns it as text.
///
/// # Panics
///
/// When `output` is not exactly twice as long as `input`: every byte of it
/// must be written for the text to be what this returns.
#[inline]
pub(crate) fn encode_text<'o, const UPPER: bool>(input: &[u8], output: &'o mut [u8]) -> &'o str {
    assert_eq!(
        output.len(),
        2 * input.len(),
        "a base16 rendering is two digits per input byte"
    );
    encode_bytes::<UPPER>(input, output);
    #[cfg(target_family = "wasm")]
    {
        checked_text(output)
    }
    #[cfg(not(target_family = "wasm"))]
    {
        debug_assert!(output.is_ascii());
        // SAFETY: `encode_bytes` writes every byte of `output` (checked above to
        // be exactly two per input byte), and every path it runs writes only
        // digits of the two sixteen-digit base16 alphabets: the compare-select
        // loop computes `n + b'0'` plus 0, 39 or 7 for a nibble `n < 16`, and
        // the AVX2, SSSE3 and NEON kernels look each nibble, masked to
        // `0..16`, up in a sixteen-byte alphabet table. Those bytes are ASCII,
        // and ASCII is UTF-8.
        unsafe { core::str::from_utf8_unchecked(output) }
    }
}

/// The digits as text on the base path, which checks them.
#[cfg(target_family = "wasm")]
fn checked_text(digits: &[u8]) -> &str {
    match core::str::from_utf8(digits) {
        Ok(text) => text,
        Err(_) => unreachable!("base16 digits are ASCII"),
    }
}

/// The base16 rendering of `input` as an owned `String`: [`encode_text`]
/// into a buffer of exactly the right length.
#[cfg(feature = "std")]
pub(crate) fn encode_string<const UPPER: bool>(input: &[u8]) -> std::string::String {
    let mut digits = std::vec![0_u8; 2 * input.len()];
    #[cfg(target_family = "wasm")]
    {
        // One check of the digits, on the owned buffer.
        encode_bytes::<UPPER>(input, &mut digits);
        match std::string::String::from_utf8(digits) {
            Ok(text) => text,
            Err(_) => unreachable!("base16 digits are ASCII"),
        }
    }
    #[cfg(not(target_family = "wasm"))]
    {
        let _ = encode_text::<UPPER>(input, &mut digits);
        // SAFETY: `encode_text` wrote every byte of `digits` as an ASCII
        // base16 digit (see its SAFETY comment), so the buffer is UTF-8.
        unsafe { std::string::String::from_utf8_unchecked(digits) }
    }
}

/// The base16 alphabet, RFC 4648 §8's in upper case and with `a`–`f` for
/// 10–15 otherwise: the vector kernels' lookup table.
#[cfg(any(
    target_arch = "x86_64",
    all(target_arch = "aarch64", target_endian = "little"),
    all(target_arch = "wasm32", target_feature = "simd128")
))]
const fn alphabet(upper: bool) -> &'static [u8; 16] {
    if upper {
        b"0123456789ABCDEF"
    } else {
        b"0123456789abcdef"
    }
}

/// AVX2 and SSSE3 `pshufb`.
#[cfg(target_arch = "x86_64")]
mod x86_64 {
    use core::arch::x86_64::{
        __m128i, __m256i, _mm_and_si128, _mm_cvtsi128_si64, _mm_set_epi64x, _mm_set1_epi8,
        _mm_shuffle_epi8, _mm_srli_epi16, _mm_unpackhi_epi8, _mm_unpackhi_epi64, _mm_unpacklo_epi8,
        _mm256_and_si256, _mm256_broadcastsi128_si256, _mm256_castsi256_si128,
        _mm256_extracti128_si256, _mm256_set_m128i, _mm256_set1_epi8, _mm256_shuffle_epi8,
        _mm256_srli_epi16, _mm256_unpackhi_epi8, _mm256_unpacklo_epi8,
    };

    use super::{alphabet, encode_portable};

    /// Sixteen bytes as a vector, byte `i` in lane `i`.
    #[inline]
    #[target_feature(enable = "sse2")]
    #[expect(
        clippy::cast_possible_truncation,
        reason = "each half of the sixteen bytes is one lane"
    )]
    fn load(bytes: &[u8; 16]) -> __m128i {
        let whole = u128::from_le_bytes(*bytes).cast_signed();
        let [low, high] = [whole as i64, (whole >> 64) as i64];
        _mm_set_epi64x(high, low)
    }

    /// Writes a vector's sixteen lanes, lane `i` to byte `i`.
    #[inline]
    #[target_feature(enable = "sse2")]
    fn store(bytes: &mut [u8; 16], vector: __m128i) {
        let (halves, _) = bytes.as_chunks_mut::<8>();
        halves[0] = _mm_cvtsi128_si64(vector).to_le_bytes();
        halves[1] = _mm_cvtsi128_si64(_mm_unpackhi_epi64(vector, vector)).to_le_bytes();
    }

    /// Sixteen input bytes per step: the high and low nibbles of every byte,
    /// each looked up in the alphabet with `pshufb`, then interleaved
    /// high-first into thirty-two characters. The tail after the last whole
    /// step is encoded by the portable compare-select loop.
    #[target_feature(enable = "ssse3")]
    pub(super) fn hex_kernel(input: &[u8], output: &mut [u8], upper: bool) {
        let alphabet = load(alphabet(upper));
        let low_nibble = _mm_set1_epi8(0x0f);
        let (chunks, tail) = input.as_chunks::<16>();
        let (pairs, _) = output.as_chunks_mut::<32>();
        for (chunk, pair) in chunks.iter().zip(pairs.iter_mut()) {
            let bytes = load(chunk);
            // A 16-bit shift moves the neighbouring byte's low bits into each
            // byte's top nibble; the mask discards them.
            let high = _mm_and_si128(_mm_srli_epi16::<4>(bytes), low_nibble);
            let low = _mm_and_si128(bytes, low_nibble);
            let high = _mm_shuffle_epi8(alphabet, high);
            let low = _mm_shuffle_epi8(alphabet, low);
            let (halves, _) = pair.as_chunks_mut::<16>();
            store(&mut halves[0], _mm_unpacklo_epi8(high, low));
            store(&mut halves[1], _mm_unpackhi_epi8(high, low));
        }
        let done = chunks.len() * 16;
        encode_portable(tail, &mut output[2 * done..], upper);
    }

    /// Thirty-two bytes as a vector, byte `i` in lane `i`.
    #[inline]
    #[target_feature(enable = "avx2")]
    fn load_wide(bytes: &[u8; 32]) -> __m256i {
        let (halves, _) = bytes.as_chunks::<16>();
        _mm256_set_m128i(load(&halves[1]), load(&halves[0]))
    }

    /// The step of [`hex_kernel`] on thirty-two input bytes. An interleave
    /// works within each half of a vector, so the four halves are stored in
    /// the order of the input. The tail after the last whole step is encoded
    /// by [`hex_kernel`].
    #[target_feature(enable = "avx2")]
    pub(super) fn wide_kernel(input: &[u8], output: &mut [u8], upper: bool) {
        let digits = _mm256_broadcastsi128_si256(load(alphabet(upper)));
        let low_nibble = _mm256_set1_epi8(0x0f);
        let (chunks, tail) = input.as_chunks::<32>();
        let (pairs, _) = output.as_chunks_mut::<64>();
        for (chunk, pair) in chunks.iter().zip(pairs.iter_mut()) {
            let bytes = load_wide(chunk);
            let high = _mm256_and_si256(_mm256_srli_epi16::<4>(bytes), low_nibble);
            let low = _mm256_and_si256(bytes, low_nibble);
            let high = _mm256_shuffle_epi8(digits, high);
            let low = _mm256_shuffle_epi8(digits, low);
            let outer = _mm256_unpacklo_epi8(high, low);
            let inner = _mm256_unpackhi_epi8(high, low);
            let (quarters, _) = pair.as_chunks_mut::<16>();
            store(&mut quarters[0], _mm256_castsi256_si128(outer));
            store(&mut quarters[1], _mm256_castsi256_si128(inner));
            store(&mut quarters[2], _mm256_extracti128_si256::<1>(outer));
            store(&mut quarters[3], _mm256_extracti128_si256::<1>(inner));
        }
        let done = chunks.len() * 32;
        hex_kernel(tail, &mut output[2 * done..], upper);
    }
}

/// NEON `tbl`.
#[cfg(all(target_arch = "aarch64", target_endian = "little"))]
mod aarch64 {
    use core::arch::aarch64::{
        uint8x16_t, vandq_u8, vdupq_n_u8, vdupq_n_u64, vgetq_lane_u64, vqtbl1q_u8,
        vreinterpretq_u8_u64, vreinterpretq_u64_u8, vsetq_lane_u64, vshrq_n_u8, vzip1q_u8,
        vzip2q_u8,
    };

    use super::{alphabet, encode_portable};

    /// Sixteen bytes as a vector, byte `i` in lane `i`.
    #[inline]
    #[target_feature(enable = "neon")]
    #[expect(
        clippy::cast_possible_truncation,
        reason = "each half of the sixteen bytes is one lane"
    )]
    fn load(bytes: &[u8; 16]) -> uint8x16_t {
        let whole = u128::from_le_bytes(*bytes);
        let [low, high] = [whole as u64, (whole >> 64) as u64];
        vreinterpretq_u8_u64(vsetq_lane_u64::<1>(high, vdupq_n_u64(low)))
    }

    /// Writes a vector's sixteen lanes, lane `i` to byte `i`.
    #[inline]
    #[target_feature(enable = "neon")]
    fn store(bytes: &mut [u8; 16], vector: uint8x16_t) {
        let words = vreinterpretq_u64_u8(vector);
        let (halves, _) = bytes.as_chunks_mut::<8>();
        halves[0] = vgetq_lane_u64::<0>(words).to_le_bytes();
        halves[1] = vgetq_lane_u64::<1>(words).to_le_bytes();
    }

    /// Sixteen input bytes per step: the high and low nibbles of every byte,
    /// each looked up in the alphabet with `tbl`, then zipped high-first into
    /// thirty-two characters. The tail after the last whole step is encoded by
    /// the portable compare-select loop.
    #[target_feature(enable = "neon")]
    pub(super) fn hex_kernel(input: &[u8], output: &mut [u8], upper: bool) {
        let alphabet = load(alphabet(upper));
        let low_nibble = vdupq_n_u8(0x0f);
        let (chunks, tail) = input.as_chunks::<16>();
        let (pairs, _) = output.as_chunks_mut::<32>();
        for (chunk, pair) in chunks.iter().zip(pairs.iter_mut()) {
            let bytes = load(chunk);
            let high = vqtbl1q_u8(alphabet, vshrq_n_u8::<4>(bytes));
            let low = vqtbl1q_u8(alphabet, vandq_u8(bytes, low_nibble));
            let (halves, _) = pair.as_chunks_mut::<16>();
            store(&mut halves[0], vzip1q_u8(high, low));
            store(&mut halves[1], vzip2q_u8(high, low));
        }
        let done = chunks.len() * 16;
        encode_portable(tail, &mut output[2 * done..], upper);
    }
}

/// `i8x16.swizzle`.
#[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
mod wasm32 {
    use core::arch::wasm32::{
        i8x16_swizzle, u8x16_shr, u8x16_shuffle, u8x16_splat, u64x2, u64x2_extract_lane, v128,
        v128_and,
    };

    use super::{alphabet, encode_portable};

    /// Sixteen bytes as a vector, byte `i` in lane `i`.
    #[inline]
    #[expect(
        clippy::cast_possible_truncation,
        reason = "each half of the sixteen bytes is one lane"
    )]
    fn load(bytes: &[u8; 16]) -> v128 {
        let whole = u128::from_le_bytes(*bytes);
        u64x2(whole as u64, (whole >> 64) as u64)
    }

    /// Writes a vector's sixteen lanes, lane `i` to byte `i`.
    #[inline]
    fn store(bytes: &mut [u8; 16], vector: v128) {
        let (halves, _) = bytes.as_chunks_mut::<8>();
        halves[0] = u64x2_extract_lane::<0>(vector).to_le_bytes();
        halves[1] = u64x2_extract_lane::<1>(vector).to_le_bytes();
    }

    /// Sixteen input bytes per step: the high and low nibbles of every byte,
    /// each looked up in the alphabet with `i8x16.swizzle`, then interleaved
    /// high-first into thirty-two characters. The tail after the last whole
    /// step is encoded by the portable compare-select loop.
    pub(super) fn hex_encode(input: &[u8], output: &mut [u8], upper: bool) {
        let alphabet = load(alphabet(upper));
        let low_nibble = u8x16_splat(0x0f);
        let (chunks, tail) = input.as_chunks::<16>();
        let (pairs, _) = output.as_chunks_mut::<32>();
        for (chunk, pair) in chunks.iter().zip(pairs.iter_mut()) {
            let bytes = load(chunk);
            let high = i8x16_swizzle(alphabet, u8x16_shr(bytes, 4));
            let low = i8x16_swizzle(alphabet, v128_and(bytes, low_nibble));
            let (halves, _) = pair.as_chunks_mut::<16>();
            store(
                &mut halves[0],
                u8x16_shuffle::<0, 16, 1, 17, 2, 18, 3, 19, 4, 20, 5, 21, 6, 22, 7, 23>(high, low),
            );
            store(
                &mut halves[1],
                u8x16_shuffle::<8, 24, 9, 25, 10, 26, 11, 27, 12, 28, 13, 29, 14, 30, 15, 31>(
                    high, low,
                ),
            );
        }
        let done = chunks.len() * 16;
        encode_portable(tail, &mut output[2 * done..], upper);
    }
}
