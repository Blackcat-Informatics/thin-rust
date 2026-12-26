// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The kernel of little-endian 64-bit Arm: four lanes.

use core::arch::aarch64::{
    uint32x4_t, vaddq_u32, vbslq_u32, vcombine_u32, vcreate_u32, vdupq_n_u32, veorq_u32,
    vgetq_lane_u64, vreinterpretq_u16_u32, vreinterpretq_u32_u16, vreinterpretq_u32_u64,
    vreinterpretq_u64_u32, vrev32q_u16, vshlq_n_u32, vsriq_n_u32, vuzp1q_u32, vuzp2q_u32,
    vzip1q_u32, vzip1q_u64, vzip2q_u32, vzip2q_u64,
};

#[derive(Clone, Copy)]
struct V(uint32x4_t);

impl V {
    #[inline]
    #[target_feature(enable = "neon")]
    fn splat(word: u32) -> Self {
        Self(vdupq_n_u32(word))
    }

    #[inline]
    #[target_feature(enable = "neon")]
    fn load([a, b, c, d]: [u32; 4]) -> Self {
        let pair = |low, high| vcreate_u32(u64::from(low) | u64::from(high) << 32);
        Self(vcombine_u32(pair(a, b), pair(c, d)))
    }

    #[inline]
    #[target_feature(enable = "neon")]
    fn store(self) -> [u32; 4] {
        let pairs = vreinterpretq_u64_u32(self.0);
        let [a, b] = halves(vgetq_lane_u64::<0>(pairs));
        let [c, d] = halves(vgetq_lane_u64::<1>(pairs));
        [a, b, c, d]
    }

    #[inline]
    #[target_feature(enable = "neon")]
    fn add(self, other: Self) -> Self {
        Self(vaddq_u32(self.0, other.0))
    }

    #[inline]
    #[target_feature(enable = "neon")]
    fn xor(self, other: Self) -> Self {
        Self(veorq_u32(self.0, other.0))
    }

    /// Rotated right by `R` bits, which is left by `L`.
    #[inline]
    #[target_feature(enable = "neon")]
    fn rotr<const R: i32, const L: i32>(self) -> Self {
        if R == 16 {
            let halfwords = vreinterpretq_u16_u32(self.0);
            return Self(vreinterpretq_u32_u16(vrev32q_u16(halfwords)));
        }
        Self(vsriq_n_u32::<R>(vshlq_n_u32::<L>(self.0), self.0))
    }

    /// `yes` where the mask is all ones, `self` where it is zero.
    #[inline]
    #[target_feature(enable = "neon")]
    fn select(self, mask: Self, yes: Self) -> Self {
        Self(vbslq_u32(mask.0, yes.0, self.0))
    }

    /// Every second word of `self` and then of `next`: those from the first,
    /// and those from the second.
    #[inline]
    #[target_feature(enable = "neon")]
    fn deal(self, next: Self) -> [Self; 2] {
        [
            Self(vuzp1q_u32(self.0, next.0)),
            Self(vuzp2q_u32(self.0, next.0)),
        ]
    }
}

/// The words of one block of each lane, word `i` in vector `i`.
#[inline]
#[target_feature(enable = "neon")]
fn load_block(blocks: &[&Block; 4]) -> [V; 16] {
    let mut words = [V::splat(0); 16];
    for quarter in 0..4 {
        let row = |lane: usize| {
            let (halves, _) = blocks[lane].as_chunks::<8>();
            let half = |at: usize| vcreate_u32(u64::from_le_bytes(halves[at]));
            vcombine_u32(half(2 * quarter), half(2 * quarter + 1))
        };
        let (a, b, c, d) = (row(0), row(1), row(2), row(3));
        let low = |x, y| vreinterpretq_u64_u32(vzip1q_u32(x, y));
        let high = |x, y| vreinterpretq_u64_u32(vzip2q_u32(x, y));
        let (ab, cd) = (low(a, b), low(c, d));
        words[4 * quarter] = V(vreinterpretq_u32_u64(vzip1q_u64(ab, cd)));
        words[4 * quarter + 1] = V(vreinterpretq_u32_u64(vzip2q_u64(ab, cd)));
        let (ab, cd) = (high(a, b), high(c, d));
        words[4 * quarter + 2] = V(vreinterpretq_u32_u64(vzip1q_u64(ab, cd)));
        words[4 * quarter + 3] = V(vreinterpretq_u32_u64(vzip2q_u64(ab, cd)));
    }
    words
}

crate::lanes::finish_on_registers!("neon");
crate::lanes::lanes!("neon", 4, 2688);
