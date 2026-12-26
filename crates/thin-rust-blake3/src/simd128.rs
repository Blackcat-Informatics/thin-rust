// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The kernel of WebAssembly built with `simd128`: four lanes. It is safe code
//! throughout.

use core::arch::wasm32::{
    i8x16_shuffle, i32x4_shuffle, u32x4, u32x4_add, u32x4_extract_lane, u32x4_shl, u32x4_shr,
    u32x4_splat, u64x2, v128, v128_bitselect, v128_or, v128_xor,
};

#[derive(Clone, Copy)]
struct V(v128);

impl V {
    #[inline]
    #[target_feature(enable = "simd128")]
    fn splat(word: u32) -> Self {
        Self(u32x4_splat(word))
    }

    #[inline]
    #[target_feature(enable = "simd128")]
    fn load([a, b, c, d]: [u32; 4]) -> Self {
        Self(u32x4(a, b, c, d))
    }

    #[inline]
    #[target_feature(enable = "simd128")]
    fn store(self) -> [u32; 4] {
        [
            u32x4_extract_lane::<0>(self.0),
            u32x4_extract_lane::<1>(self.0),
            u32x4_extract_lane::<2>(self.0),
            u32x4_extract_lane::<3>(self.0),
        ]
    }

    #[inline]
    #[target_feature(enable = "simd128")]
    fn add(self, other: Self) -> Self {
        Self(u32x4_add(self.0, other.0))
    }

    #[inline]
    #[target_feature(enable = "simd128")]
    fn xor(self, other: Self) -> Self {
        Self(v128_xor(self.0, other.0))
    }

    /// Rotated right by `R` bits, which is left by `L`. A rotation by 8 or 16
    /// bits moves whole bytes.
    #[inline]
    #[target_feature(enable = "simd128")]
    fn rotr<const R: u32, const L: u32>(self) -> Self {
        let v = self.0;
        Self(match R {
            16 => i8x16_shuffle::<2, 3, 0, 1, 6, 7, 4, 5, 10, 11, 8, 9, 14, 15, 12, 13>(v, v),
            8 => i8x16_shuffle::<1, 2, 3, 0, 5, 6, 7, 4, 9, 10, 11, 8, 13, 14, 15, 12>(v, v),
            _ => v128_or(u32x4_shr(v, R), u32x4_shl(v, L)),
        })
    }

    /// `yes` where the mask is all ones, `self` where it is zero.
    #[inline]
    #[target_feature(enable = "simd128")]
    fn select(self, mask: Self, yes: Self) -> Self {
        Self(v128_bitselect(yes.0, self.0, mask.0))
    }

    /// Every second word of `self` and then of `next`: those from the first,
    /// and those from the second.
    #[inline]
    #[target_feature(enable = "simd128")]
    fn deal(self, next: Self) -> [Self; 2] {
        [
            Self(i32x4_shuffle::<0, 2, 4, 6>(self.0, next.0)),
            Self(i32x4_shuffle::<1, 3, 5, 7>(self.0, next.0)),
        ]
    }
}

/// The words of one block of each lane, word `i` in vector `i`.
#[inline]
#[target_feature(enable = "simd128")]
fn load_block(blocks: &[&Block; 4]) -> [V; 16] {
    let mut words = [V::splat(0); 16];
    for quarter in 0..4 {
        let row = |lane: usize| {
            let (halves, _) = blocks[lane].as_chunks::<8>();
            let half = |at: usize| u64::from_le_bytes(halves[at]);
            u64x2(half(2 * quarter), half(2 * quarter + 1))
        };
        let (a, b, c, d) = (row(0), row(1), row(2), row(3));
        let (ab, cd) = (
            i32x4_shuffle::<0, 4, 1, 5>(a, b),
            i32x4_shuffle::<0, 4, 1, 5>(c, d),
        );
        words[4 * quarter] = V(i32x4_shuffle::<0, 1, 4, 5>(ab, cd));
        words[4 * quarter + 1] = V(i32x4_shuffle::<2, 3, 6, 7>(ab, cd));
        let (ab, cd) = (
            i32x4_shuffle::<2, 6, 3, 7>(a, b),
            i32x4_shuffle::<2, 6, 3, 7>(c, d),
        );
        words[4 * quarter + 2] = V(i32x4_shuffle::<0, 1, 4, 5>(ab, cd));
        words[4 * quarter + 3] = V(i32x4_shuffle::<2, 3, 6, 7>(ab, cd));
    }
    words
}

crate::lanes::finish_on_registers!("simd128");
crate::lanes::lanes!("simd128", 4, 2240);
