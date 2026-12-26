// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The kernels of x86-64: four lanes with SSE2, eight with AVX2 and sixteen
//! with AVX-512. A single compression runs on the general registers, which is
//! faster than any of these vectors.

#![expect(
    clippy::many_single_char_names,
    reason = "a letter for each word or vector, in their order"
)]

use core::arch::x86_64::{
    __m256i, __m512i, _mm256_extract_epi64, _mm512_castsi512_si256, _mm512_extracti64x4_epi64,
};

use crate::portable::halves;

/// The little-endian quadword at the numbered place of a block.
#[inline]
fn quadword(block: &[u8; 64], at: usize) -> i64 {
    i64::from_le_bytes(block.as_chunks().0[at])
}

/// The most bytes that the four and eight lanes leave to the general registers.
///
/// A build with `avx512vl` rotates and selects in one instruction and has twice
/// the registers. Its lanes gain earlier, from `with_vl` on.
const fn alone(with_vl: usize) -> usize {
    if cfg!(target_feature = "avx512vl") {
        with_vl
    } else {
        2176
    }
}

/// Four words in a 128-bit vector. The two builds of it differ in the
/// rotations by whole bytes.
macro_rules! four {
    ($feature:literal, $rotate:ident) => {
        use super::quadword;
        use core::arch::x86_64::{
            __m128i, _mm_add_epi32, _mm_and_si128, _mm_andnot_si128, _mm_castps_si128,
            _mm_castsi128_ps, _mm_cvtsi128_si64, _mm_or_si128, _mm_set_epi32, _mm_set_epi64x,
            _mm_set1_epi32, _mm_shuffle_ps, _mm_slli_epi32, _mm_srli_epi32, _mm_unpackhi_epi32,
            _mm_unpackhi_epi64, _mm_unpacklo_epi32, _mm_unpacklo_epi64, _mm_xor_si128,
        };

        #[derive(Clone, Copy)]
        struct V(__m128i);

        impl V {
            #[inline]
            #[target_feature(enable = $feature)]
            fn splat(word: u32) -> Self {
                Self(_mm_set1_epi32(word.cast_signed()))
            }

            #[inline]
            #[target_feature(enable = $feature)]
            fn load(words: [u32; 4]) -> Self {
                let [a, b, c, d] = words.map(u32::cast_signed);
                Self(_mm_set_epi32(d, c, b, a))
            }

            #[inline]
            #[target_feature(enable = $feature)]
            fn store(self) -> [u32; 4] {
                let low = _mm_cvtsi128_si64(self.0).cast_unsigned();
                let high = _mm_cvtsi128_si64(_mm_unpackhi_epi64(self.0, self.0)).cast_unsigned();
                let ([a, b], [c, d]) = (halves(low), halves(high));
                [a, b, c, d]
            }

            #[inline]
            #[target_feature(enable = $feature)]
            fn add(self, other: Self) -> Self {
                Self(_mm_add_epi32(self.0, other.0))
            }

            #[inline]
            #[target_feature(enable = $feature)]
            fn xor(self, other: Self) -> Self {
                Self(_mm_xor_si128(self.0, other.0))
            }

            /// Rotated right by `R` bits, which is left by `L`.
            #[inline]
            #[target_feature(enable = $feature)]
            fn rotr<const R: i32, const L: i32>(self) -> Self {
                $rotate!(self, R, L)
            }

            /// `yes` where the mask is all ones, `self` where it is zero.
            #[inline]
            #[target_feature(enable = $feature)]
            fn select(self, mask: Self, yes: Self) -> Self {
                Self(_mm_or_si128(
                    _mm_and_si128(mask.0, yes.0),
                    _mm_andnot_si128(mask.0, self.0),
                ))
            }

            /// Every second word of `self` and then of `next`: those from the
            /// first, and those from the second.
            #[inline]
            #[target_feature(enable = $feature)]
            fn deal(self, next: Self) -> [Self; 2] {
                let (low, high) = (_mm_castsi128_ps(self.0), _mm_castsi128_ps(next.0));
                [
                    Self(_mm_castps_si128(_mm_shuffle_ps::<0x88>(low, high))),
                    Self(_mm_castps_si128(_mm_shuffle_ps::<0xdd>(low, high))),
                ]
            }
        }

        /// The words of one block of each lane, word `i` in vector `i`.
        #[inline]
        #[target_feature(enable = $feature)]
        fn load_block(blocks: &[&Block; 4]) -> [V; 16] {
            let mut words = [V::splat(0); 16];
            for quarter in 0..4 {
                let row = |lane: usize| {
                    let block = blocks[lane];
                    _mm_set_epi64x(
                        quadword(block, 2 * quarter + 1),
                        quadword(block, 2 * quarter),
                    )
                };
                let (a, b, c, d) = (row(0), row(1), row(2), row(3));
                let (ab, cd) = (_mm_unpacklo_epi32(a, b), _mm_unpacklo_epi32(c, d));
                words[4 * quarter] = V(_mm_unpacklo_epi64(ab, cd));
                words[4 * quarter + 1] = V(_mm_unpackhi_epi64(ab, cd));
                let (ab, cd) = (_mm_unpackhi_epi32(a, b), _mm_unpackhi_epi32(c, d));
                words[4 * quarter + 2] = V(_mm_unpacklo_epi64(ab, cd));
                words[4 * quarter + 3] = V(_mm_unpackhi_epi64(ab, cd));
            }
            words
        }

        crate::lanes::finish_on_registers!($feature);
        crate::lanes::lanes!($feature, 4, super::alone(1728));
    };
}

/// A rotation by 16 bits exchanges halfwords, and every other one shifts twice.
macro_rules! rotate_by_shifts {
    ($value:expr, $right:ident, $left:ident) => {
        if $right == 16 {
            Self(_mm_shufflehi_epi16::<0xb1>(_mm_shufflelo_epi16::<0xb1>(
                $value.0,
            )))
        } else {
            Self(_mm_or_si128(
                _mm_srli_epi32::<$right>($value.0),
                _mm_slli_epi32::<$left>($value.0),
            ))
        }
    };
}

/// A rotation by 8 or 16 bits moves whole bytes, and every other one shifts
/// twice.
macro_rules! rotate_by_bytes {
    ($value:expr, $right:ident, $left:ident) => {
        match $right {
            16 => Self(_mm_shuffle_epi8(
                $value.0,
                _mm_set_epi8(13, 12, 15, 14, 9, 8, 11, 10, 5, 4, 7, 6, 1, 0, 3, 2),
            )),
            8 => Self(_mm_shuffle_epi8(
                $value.0,
                _mm_set_epi8(12, 15, 14, 13, 8, 11, 10, 9, 4, 7, 6, 5, 0, 3, 2, 1),
            )),
            _ => Self(_mm_or_si128(
                _mm_srli_epi32::<$right>($value.0),
                _mm_slli_epi32::<$left>($value.0),
            )),
        }
    };
}

/// Four lanes with the instructions that every x86-64 processor has.
pub(crate) mod sse2 {
    use core::arch::x86_64::{_mm_shufflehi_epi16, _mm_shufflelo_epi16};

    four!("sse2", rotate_by_shifts);
}

/// Four lanes with the instructions of AVX2.
mod four_avx2 {
    use core::arch::x86_64::{_mm_set_epi8, _mm_shuffle_epi8};

    four!("avx2", rotate_by_bytes);
}

/// Eight lanes, and four for the work that fills no more.
pub(crate) mod avx2 {
    use super::{eight, four_avx2};
    use crate::Hash;
    use crate::portable::{Block, CHUNK_LEN};
    use crate::tree::{Mode, Node};

    pub(crate) use eight::WIDTH;
    pub(crate) use four_avx2::ALONE;

    #[target_feature(enable = "avx2")]
    pub(crate) fn tree(data: &[u8], counter: u64, mode: &Mode, top: Option<u32>) -> [u32; 16] {
        if data.len() <= four_avx2::WIDTH * CHUNK_LEN {
            four_avx2::tree(data, counter, mode, top)
        } else {
            eight::tree(data, counter, mode, top)
        }
    }

    #[target_feature(enable = "avx2")]
    pub(crate) fn messages(inputs: &[&[u8]], out: &mut [Hash], mode: &Mode) {
        if inputs.len() <= four_avx2::WIDTH {
            four_avx2::messages(inputs, out, mode);
        } else {
            eight::messages(inputs, out, mode);
        }
    }

    #[target_feature(enable = "avx2")]
    pub(crate) fn expand(root: &Node, number: u64, out: &mut [Block]) {
        if out.len() <= four_avx2::WIDTH {
            four_avx2::expand(root, number, out);
        } else {
            eight::expand(root, number, out);
        }
    }
}

/// Eight lanes in 256-bit vectors.
mod eight {
    use core::arch::x86_64::{
        __m256i, _mm256_add_epi32, _mm256_and_si256, _mm256_andnot_si256, _mm256_castps_si256,
        _mm256_castsi256_ps, _mm256_or_si256, _mm256_permute2x128_si256, _mm256_permute4x64_epi64,
        _mm256_set_epi8, _mm256_set_epi32, _mm256_set_epi64x, _mm256_set1_epi32,
        _mm256_shuffle_epi8, _mm256_shuffle_ps, _mm256_slli_epi32, _mm256_srli_epi32,
        _mm256_unpackhi_epi32, _mm256_unpackhi_epi64, _mm256_unpacklo_epi32, _mm256_unpacklo_epi64,
        _mm256_xor_si256,
    };

    use super::{quadword, store_256};

    #[derive(Clone, Copy)]
    struct V(__m256i);

    impl V {
        #[inline]
        #[target_feature(enable = "avx2")]
        fn splat(word: u32) -> Self {
            Self(_mm256_set1_epi32(word.cast_signed()))
        }

        #[inline]
        #[target_feature(enable = "avx2")]
        fn load(words: [u32; 8]) -> Self {
            let [a, b, c, d, e, f, g, h] = words.map(u32::cast_signed);
            Self(_mm256_set_epi32(h, g, f, e, d, c, b, a))
        }

        #[inline]
        #[target_feature(enable = "avx2")]
        fn store(self) -> [u32; 8] {
            store_256(self.0)
        }

        #[inline]
        #[target_feature(enable = "avx2")]
        fn add(self, other: Self) -> Self {
            Self(_mm256_add_epi32(self.0, other.0))
        }

        #[inline]
        #[target_feature(enable = "avx2")]
        fn xor(self, other: Self) -> Self {
            Self(_mm256_xor_si256(self.0, other.0))
        }

        #[inline]
        #[target_feature(enable = "avx2")]
        fn rotr<const R: i32, const L: i32>(self) -> Self {
            Self(match R {
                16 => _mm256_shuffle_epi8(
                    self.0,
                    _mm256_set_epi8(
                        13, 12, 15, 14, 9, 8, 11, 10, 5, 4, 7, 6, 1, 0, 3, 2, 13, 12, 15, 14, 9, 8,
                        11, 10, 5, 4, 7, 6, 1, 0, 3, 2,
                    ),
                ),
                8 => _mm256_shuffle_epi8(
                    self.0,
                    _mm256_set_epi8(
                        12, 15, 14, 13, 8, 11, 10, 9, 4, 7, 6, 5, 0, 3, 2, 1, 12, 15, 14, 13, 8,
                        11, 10, 9, 4, 7, 6, 5, 0, 3, 2, 1,
                    ),
                ),
                _ => _mm256_or_si256(
                    _mm256_srli_epi32::<R>(self.0),
                    _mm256_slli_epi32::<L>(self.0),
                ),
            })
        }

        #[inline]
        #[target_feature(enable = "avx2")]
        fn select(self, mask: Self, yes: Self) -> Self {
            Self(_mm256_or_si256(
                _mm256_and_si256(mask.0, yes.0),
                _mm256_andnot_si256(mask.0, self.0),
            ))
        }

        #[inline]
        #[target_feature(enable = "avx2")]
        fn deal(self, next: Self) -> [Self; 2] {
            let (low, high) = (_mm256_castsi256_ps(self.0), _mm256_castsi256_ps(next.0));
            // The shuffle works in each half, so its quadwords are in the order
            // 0, 2, 1, 3.
            let sorted = |mixed| Self(_mm256_permute4x64_epi64::<0xd8>(_mm256_castps_si256(mixed)));
            [
                sorted(_mm256_shuffle_ps::<0x88>(low, high)),
                sorted(_mm256_shuffle_ps::<0xdd>(low, high)),
            ]
        }
    }

    /// The words of one block of each lane, word `i` in vector `i`.
    #[inline]
    #[target_feature(enable = "avx2")]
    fn load_block(blocks: &[&Block; 8]) -> [V; 16] {
        let mut words = [V::splat(0); 16];
        for half in 0..2 {
            let mut rows = [_mm256_set1_epi32(0); 8];
            for (row, block) in rows.iter_mut().zip(blocks) {
                *row = _mm256_set_epi64x(
                    quadword(block, 4 * half + 3),
                    quadword(block, 4 * half + 2),
                    quadword(block, 4 * half + 1),
                    quadword(block, 4 * half),
                );
            }
            let mut twos = rows;
            for (two, row) in twos
                .as_chunks_mut::<2>()
                .0
                .iter_mut()
                .zip(rows.as_chunks::<2>().0)
            {
                two[0] = _mm256_unpacklo_epi32(row[0], row[1]);
                two[1] = _mm256_unpackhi_epi32(row[0], row[1]);
            }
            let mut fours = twos;
            for (four, two) in fours
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(twos.as_chunks::<4>().0)
            {
                four[0] = _mm256_unpacklo_epi64(two[0], two[2]);
                four[1] = _mm256_unpackhi_epi64(two[0], two[2]);
                four[2] = _mm256_unpacklo_epi64(two[1], two[3]);
                four[3] = _mm256_unpackhi_epi64(two[1], two[3]);
            }
            for word in 0..4 {
                let (low, high) = (fours[word], fours[word + 4]);
                words[8 * half + word] = V(_mm256_permute2x128_si256::<0x20>(low, high));
                words[8 * half + word + 4] = V(_mm256_permute2x128_si256::<0x31>(low, high));
            }
        }
        words
    }

    crate::lanes::finish_on_registers!("avx2");
    crate::lanes::lanes!("avx2", 8, super::alone(1536));
}

/// Sixteen lanes, and a row of each chunk for the trees of up to four.
pub(crate) mod avx512 {
    use super::{rows, sixteen};
    use crate::tree::Mode;

    pub(crate) use sixteen::{WIDTH, expand, messages};

    /// [`Lanes::alone`](crate::kernel::Lanes::alone) of the rows, which take the
    /// short messages. On a free core they lose up to 13 percent below 1,473
    /// bytes. They start earlier, because they gain more than that when the other
    /// thread of the core is busy. The tail of a long message has the greater
    /// value of the sixteen lanes.
    pub(crate) const ALONE: usize = 1280;

    #[target_feature(enable = "avx512f")]
    pub(crate) fn tree(data: &[u8], counter: u64, mode: &Mode, top: Option<u32>) -> [u32; 16] {
        if data.len() <= 4 * crate::portable::CHUNK_LEN {
            rows::tree(data, counter, mode, top)
        } else {
            sixteen::tree(data, counter, mode, top)
        }
    }
}

/// Sixteen lanes in 512-bit vectors.
mod sixteen {
    use core::arch::x86_64::{
        __m512i, _mm_unpackhi_epi32, _mm_unpackhi_epi64, _mm_unpacklo_epi32, _mm_unpacklo_epi64,
        _mm512_add_epi32, _mm512_castsi128_si512, _mm512_castsi512_si128, _mm512_inserti32x4,
        _mm512_permutex2var_epi32, _mm512_ror_epi32, _mm512_set_epi32, _mm512_set1_epi32,
        _mm512_shuffle_i32x4, _mm512_ternarylogic_epi32, _mm512_unpackhi_epi32,
        _mm512_unpackhi_epi64, _mm512_unpacklo_epi32, _mm512_unpacklo_epi64, _mm512_xor_si512,
    };

    use super::store_512;
    use crate::kernel::load_512;

    #[derive(Clone, Copy)]
    struct V(__m512i);

    impl V {
        #[inline]
        #[target_feature(enable = "avx512f")]
        fn splat(word: u32) -> Self {
            Self(_mm512_set1_epi32(word.cast_signed()))
        }

        #[inline]
        #[target_feature(enable = "avx512f")]
        fn load(words: [u32; 16]) -> Self {
            let [a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p] = words.map(u32::cast_signed);
            Self(_mm512_set_epi32(
                p, o, n, m, l, k, j, i, h, g, f, e, d, c, b, a,
            ))
        }

        #[inline]
        #[target_feature(enable = "avx512f")]
        fn store(self) -> [u32; 16] {
            store_512(self.0)
        }

        #[inline]
        #[target_feature(enable = "avx512f")]
        fn add(self, other: Self) -> Self {
            Self(_mm512_add_epi32(self.0, other.0))
        }

        #[inline]
        #[target_feature(enable = "avx512f")]
        fn xor(self, other: Self) -> Self {
            Self(_mm512_xor_si512(self.0, other.0))
        }

        #[inline]
        #[target_feature(enable = "avx512f")]
        fn rotr<const R: i32, const L: i32>(self) -> Self {
            Self(_mm512_ror_epi32::<R>(self.0))
        }

        #[inline]
        #[target_feature(enable = "avx512f")]
        fn select(self, mask: Self, yes: Self) -> Self {
            Self(_mm512_ternarylogic_epi32::<0xca>(mask.0, yes.0, self.0))
        }

        #[inline]
        #[target_feature(enable = "avx512f")]
        fn deal(self, next: Self) -> [Self; 2] {
            let even = _mm512_set_epi32(30, 28, 26, 24, 22, 20, 18, 16, 14, 12, 10, 8, 6, 4, 2, 0);
            let odd = _mm512_set_epi32(31, 29, 27, 25, 23, 21, 19, 17, 15, 13, 11, 9, 7, 5, 3, 1);
            [even, odd].map(|picked| Self(_mm512_permutex2var_epi32(self.0, picked, next.0)))
        }
    }

    /// The words of one block of each lane, word `i` in vector `i`.
    #[inline]
    #[target_feature(enable = "avx512f")]
    fn load_block(blocks: &[&Block; 16]) -> [V; 16] {
        let mut rows = [_mm512_set1_epi32(0); 16];
        for (row, block) in rows.iter_mut().zip(blocks) {
            *row = load_512(block);
        }
        let mut twos = rows;
        for (two, row) in twos
            .as_chunks_mut::<2>()
            .0
            .iter_mut()
            .zip(rows.as_chunks::<2>().0)
        {
            two[0] = _mm512_unpacklo_epi32(row[0], row[1]);
            two[1] = _mm512_unpackhi_epi32(row[0], row[1]);
        }
        let mut fours = twos;
        for (four, two) in fours
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(twos.as_chunks::<4>().0)
        {
            four[0] = _mm512_unpacklo_epi64(two[0], two[2]);
            four[1] = _mm512_unpackhi_epi64(two[0], two[2]);
            four[2] = _mm512_unpacklo_epi64(two[1], two[3]);
            four[3] = _mm512_unpackhi_epi64(two[1], two[3]);
        }
        let mut words = [V::splat(0); 16];
        for word in 0..4 {
            let [a, b, c, d] = [
                fours[word],
                fours[word + 4],
                fours[word + 8],
                fours[word + 12],
            ];
            let (ab, cd) = (
                _mm512_shuffle_i32x4::<0x44>(a, b),
                _mm512_shuffle_i32x4::<0x44>(c, d),
            );
            words[word] = V(_mm512_shuffle_i32x4::<0x88>(ab, cd));
            words[word + 4] = V(_mm512_shuffle_i32x4::<0xdd>(ab, cd));
            let (ab, cd) = (
                _mm512_shuffle_i32x4::<0xee>(a, b),
                _mm512_shuffle_i32x4::<0xee>(c, d),
            );
            words[word + 8] = V(_mm512_shuffle_i32x4::<0x88>(ab, cd));
            words[word + 12] = V(_mm512_shuffle_i32x4::<0xdd>(ab, cd));
        }
        words
    }

    /// Joins the last two to four chaining values, each in a quarter of a
    /// vector.
    #[inline]
    #[target_feature(enable = "avx512f")]
    fn finish(cv: &[V; 8], count: usize, mode: &Mode, top: Option<u32>) -> [u32; 16] {
        let [a, b, c, d, e, f, g, h] = cv.map(|word| _mm512_castsi512_si128(word.0));
        // Words `at` and `at + 1` and so on of each of the four, in turn.
        let turned = |a, b, c, d| {
            let (ab, cd) = (_mm_unpacklo_epi32(a, b), _mm_unpacklo_epi32(c, d));
            let (ef, gh) = (_mm_unpackhi_epi32(a, b), _mm_unpackhi_epi32(c, d));
            [
                _mm_unpacklo_epi64(ab, cd),
                _mm_unpackhi_epi64(ab, cd),
                _mm_unpacklo_epi64(ef, gh),
                _mm_unpackhi_epi64(ef, gh),
            ]
        };
        let (low, high) = (turned(a, b, c, d), turned(e, f, g, h));
        let two = |at: usize| {
            let pair = _mm512_castsi128_si512(low[at]);
            let pair = _mm512_inserti32x4::<1>(pair, high[at]);
            let pair = _mm512_inserti32x4::<2>(pair, low[at + 1]);
            _mm512_inserti32x4::<3>(pair, high[at + 1])
        };
        super::rows::finish([two(0), two(2)], count, mode, top)
    }

    crate::lanes::lanes!("avx512f", 16, 1664);
}

/// The words of a 512-bit vector.
#[inline]
#[target_feature(enable = "avx512f")]
fn store_512(vector: __m512i) -> [u32; 16] {
    let mut words = [0; 16];
    let vectors = [
        _mm512_castsi512_si256(vector),
        _mm512_extracti64x4_epi64::<1>(vector),
    ];
    for (words, half) in words.as_chunks_mut::<8>().0.iter_mut().zip(vectors) {
        *words = store_256(half);
    }
    words
}

/// The words of a 256-bit vector.
#[inline]
#[target_feature(enable = "avx2")]
fn store_256(vector: __m256i) -> [u32; 8] {
    let [a, b] = halves(_mm256_extract_epi64::<0>(vector).cast_unsigned());
    let [c, d] = halves(_mm256_extract_epi64::<1>(vector).cast_unsigned());
    let [e, f] = halves(_mm256_extract_epi64::<2>(vector).cast_unsigned());
    let [g, h] = halves(_mm256_extract_epi64::<3>(vector).cast_unsigned());
    [a, b, c, d, e, f, g, h]
}

/// Up to four compressions, each in the four words of its quarter of a 512-bit
/// vector. One vector holds a row of the state of every compression, so one
/// instruction advances the four quarter rounds of all of them.
mod rows {
    use core::arch::x86_64::{
        __m512i, _mm512_add_epi32, _mm512_castps_si512, _mm512_castsi512_ps, _mm512_mask_mov_epi32,
        _mm512_mask_permutexvar_epi32, _mm512_or_si512, _mm512_permutex2var_epi32,
        _mm512_ror_epi32, _mm512_set_epi32, _mm512_shuffle_epi32, _mm512_shuffle_i32x4,
        _mm512_shuffle_ps, _mm512_xor_si512,
    };

    use super::store_512;
    use crate::kernel::{REGISTERS, load_512};
    use crate::portable::{Block, CHUNK_LEN, IV, flag, halves};
    use crate::tree::{Mode, Node};

    /// The same four words in every quarter.
    #[inline]
    #[target_feature(enable = "avx512f")]
    fn repeat(words: &[u32]) -> __m512i {
        quarters([[words[0], words[1], words[2], words[3]]; 4])
    }

    /// Four words for each quarter.
    #[inline]
    #[target_feature(enable = "avx512f")]
    fn quarters(words: [[u32; 4]; 4]) -> __m512i {
        let [[a, b, c, d], [e, f, g, h], [i, j, k, l], [m, n, o, p]] =
            words.map(|quarter| quarter.map(u32::cast_signed));
        _mm512_set_epi32(p, o, n, m, l, k, j, i, h, g, f, e, d, c, b, a)
    }

    /// The indices that pick words `A` to `D` for each quarter. 0 to 3 are
    /// words of the same quarter of the first vector, 4 to 7 of the second.
    #[inline]
    #[target_feature(enable = "avx512f")]
    fn pick<const A: u32, const B: u32, const C: u32, const D: u32>() -> __m512i {
        quarters(core::array::from_fn(|quarter| {
            #[expect(clippy::cast_possible_truncation, reason = "below four")]
            [A, B, C, D].map(|word| 4 * quarter as u32 + word % 4 + word / 4 * 16)
        }))
    }

    /// The message words of a block of each quarter in the order of the first
    /// round. The columns take words 0, 2, 4 and 6 and then 1, 3, 5 and 7. The
    /// diagonals take 14, 8, 10 and 12 and then 15, 9, 11 and 13, because the
    /// second row of the state stays in place.
    #[inline]
    #[target_feature(enable = "avx512f")]
    fn message(blocks: [__m512i; 4]) -> [__m512i; 4] {
        let [a, b, c, d] = blocks;
        // Row `i` holds the words 4i to 4i + 3 of every block.
        let (ab, cd) = (
            _mm512_shuffle_i32x4::<0x44>(a, b),
            _mm512_shuffle_i32x4::<0x44>(c, d),
        );
        let first = _mm512_shuffle_i32x4::<0x88>(ab, cd);
        let second = _mm512_shuffle_i32x4::<0xdd>(ab, cd);
        let (ab, cd) = (
            _mm512_shuffle_i32x4::<0xee>(a, b),
            _mm512_shuffle_i32x4::<0xee>(c, d),
        );
        let third = _mm512_shuffle_i32x4::<0x88>(ab, cd);
        let fourth = _mm512_shuffle_i32x4::<0xdd>(ab, cd);
        let even = |x, y| {
            _mm512_castps_si512(_mm512_shuffle_ps::<0x88>(
                _mm512_castsi512_ps(x),
                _mm512_castsi512_ps(y),
            ))
        };
        let odd = |x, y| {
            _mm512_castps_si512(_mm512_shuffle_ps::<0xdd>(
                _mm512_castsi512_ps(x),
                _mm512_castsi512_ps(y),
            ))
        };
        [
            even(first, second),
            odd(first, second),
            _mm512_shuffle_epi32::<0x93>(even(third, fourth)),
            _mm512_shuffle_epi32::<0x93>(odd(third, fourth)),
        ]
    }

    /// The message words in the order of the next round, from that of a round:
    /// the permutation of the specification between the places of [`message`].
    #[inline]
    #[target_feature(enable = "avx512f")]
    fn next_round([a, b, c, d]: [__m512i; 4]) -> [__m512i; 4] {
        let one = _mm512_permutex2var_epi32(a, pick::<1, 5, 7, 2>(), b);
        let two = _mm512_permutex2var_epi32(a, pick::<3, 6, 0, 0>(), c);
        let two = _mm512_mask_permutexvar_epi32(two, 0x8888, pick::<0, 0, 0, 3>(), d);
        let three = _mm512_permutex2var_epi32(d, pick::<0, 4, 0, 1>(), b);
        let three = _mm512_mask_permutexvar_epi32(three, 0x4444, pick::<0, 0, 3, 0>(), c);
        let four = _mm512_permutex2var_epi32(c, pick::<1, 6, 0, 0>(), d);
        let four = _mm512_mask_permutexvar_epi32(four, 0x4444, pick::<0, 0, 2, 0>(), b);
        [one, two, three, four]
    }

    /// The chaining values, their first and their last four words, after one
    /// compression in each quarter. `$last` is the last row of the initial
    /// state: the counter, the length and the flags.
    ///
    /// This is a macro because the compiler keeps a function with two callers
    /// apart, and then loads the indices of the message again for every block.
    macro_rules! compressed {
        ($cv:expr, $m:expr, $last:expr) => {{
            let [mut a, mut b]: [__m512i; 2] = $cv;
            let mut m: [__m512i; 4] = $m;
            let mut c = repeat(&IV[..4]);
            let mut d: __m512i = $last;
            macro_rules! quarter_rounds {
                ($x:expr, $y:expr) => {
                    a = _mm512_add_epi32(_mm512_add_epi32(a, $x), b);
                    d = _mm512_ror_epi32::<16>(_mm512_xor_si512(d, a));
                    c = _mm512_add_epi32(c, d);
                    b = _mm512_ror_epi32::<12>(_mm512_xor_si512(b, c));
                    a = _mm512_add_epi32(_mm512_add_epi32(a, $y), b);
                    d = _mm512_ror_epi32::<8>(_mm512_xor_si512(d, a));
                    c = _mm512_add_epi32(c, d);
                    b = _mm512_ror_epi32::<7>(_mm512_xor_si512(b, c));
                };
            }
            for round in 0..7 {
                if round > 0 {
                    m = next_round(m);
                }
                quarter_rounds!(m[0], m[1]);
                // The second row is ready last, so the other three move.
                a = _mm512_shuffle_epi32::<0x93>(a);
                c = _mm512_shuffle_epi32::<0x39>(c);
                d = _mm512_shuffle_epi32::<0x4e>(d);
                quarter_rounds!(m[2], m[3]);
                a = _mm512_shuffle_epi32::<0x39>(a);
                c = _mm512_shuffle_epi32::<0x93>(c);
                d = _mm512_shuffle_epi32::<0x4e>(d);
            }
            [_mm512_xor_si512(a, c), _mm512_xor_si512(b, d)]
        }};
    }

    /// The chaining values of the nodes above the first two and the last two of
    /// four, which lie one behind the other, as the first half of a block.
    #[target_feature(enable = "avx512f")]
    fn parents(left: __m512i, right: __m512i, mode: &Mode) -> __m512i {
        let key = [repeat(&mode.key[..4]), repeat(&mode.key[4..])];
        let flags = mode.flags | flag::PARENT;
        let words = message([left, right, right, right]);
        let above = compressed!(key, words, quarters([[0, 0, 64, flags]; 4]));
        let above = _mm512_shuffle_i32x4::<0x44>(above[0], above[1]);
        _mm512_shuffle_i32x4::<0xd8>(above, above)
    }

    /// The two chaining values below the top of the tree over `data`, which has
    /// two to four chunks, or with `top` the chaining value of the top itself,
    /// whose compression takes those flags.
    #[target_feature(enable = "avx512f")]
    pub(super) fn tree(data: &[u8], counter: u64, mode: &Mode, top: Option<u32>) -> [u32; 16] {
        let count = data.len().div_ceil(CHUNK_LEN);
        // The last chunk may end early. Its last block stands apart, filled up
        // with zeros, and it alone ends in block `end`.
        let end = (data.len() - 1) % CHUNK_LEN / 64;
        let tail_at = (count - 1) * CHUNK_LEN + end * 64;
        let mut tail = [0; 64];
        tail[..data.len() - tail_at].copy_from_slice(&data[tail_at..]);
        #[expect(clippy::cast_possible_truncation, reason = "at most 64")]
        let tail_len = (data.len() - tail_at) as u32;
        let (blocks, _) = data.as_chunks::<64>();
        let of_last: u16 = 0xf << (4 * (count - 1));

        let numbers: [[u32; 2]; 4] =
            core::array::from_fn(|quarter| halves(counter.wrapping_add(quarter as u64)));
        // The last row of the state: in a block that ends no chunk, and in the
        // last block of each chunk.
        let within = quarters(numbers.map(|[low, high]| [low, high, 64, mode.flags]));
        let ending = quarters(core::array::from_fn(|chunk| {
            let length = if chunk + 1 == count { tail_len } else { 64 };
            let [low, high] = numbers[chunk];
            [low, high, length, mode.flags | flag::CHUNK_END]
        }));
        let mut cv = [repeat(&mode.key[..4]), repeat(&mode.key[4..])];
        for block in 0..16 {
            let row = |chunk: usize| -> &Block {
                if chunk + 1 < count || (chunk + 1 == count && block < end) {
                    &blocks[16 * chunk + block]
                } else {
                    &tail
                }
            };
            let m = message([
                load_512(row(0)),
                load_512(row(1)),
                load_512(row(2)),
                load_512(row(3)),
            ]);
            let mut last_row = within;
            if block == 15 {
                last_row = _mm512_mask_mov_epi32(last_row, !of_last, ending);
            }
            if block == end {
                last_row = _mm512_mask_mov_epi32(last_row, of_last, ending);
            }
            if block == 0 {
                last_row = _mm512_or_si512(last_row, repeat(&[0, 0, 0, flag::CHUNK_START]));
            }
            let next = compressed!(cv, m, last_row);
            cv = if block <= end {
                next
            } else {
                [
                    _mm512_mask_mov_epi32(next[0], of_last, cv[0]),
                    _mm512_mask_mov_epi32(next[1], of_last, cv[1]),
                ]
            };
        }
        // The chaining values of the chunks as the blocks of their two parents.
        let [first, last] = [
            _mm512_shuffle_i32x4::<0x44>(cv[0], cv[1]),
            _mm512_shuffle_i32x4::<0xee>(cv[0], cv[1]),
        ]
        .map(|halves| _mm512_shuffle_i32x4::<0xd8>(halves, halves));
        finish([first, last], count, mode, top)
    }

    /// [`crate::lanes::finish`] of chaining values that lie one behind the
    /// other, two in each vector.
    #[inline]
    #[target_feature(enable = "avx512f")]
    pub(super) fn finish(
        [first, last]: [__m512i; 2],
        count: usize,
        mode: &Mode,
        top: Option<u32>,
    ) -> [u32; 16] {
        let below = match count {
            2 => first,
            // The third has no sibling and moves up as it is.
            3 => _mm512_shuffle_i32x4::<0x44>(parents(first, last, mode), last),
            _ => parents(first, last, mode),
        };
        let mut words = store_512(below);
        if let Some(flags) = top {
            // One compression alone takes less time on the general registers.
            let mut node = Node::above(words, mode);
            node.flags |= flags;
            words[..8].copy_from_slice(&node.chaining_on(REGISTERS.compress));
        }
        words
    }
}
