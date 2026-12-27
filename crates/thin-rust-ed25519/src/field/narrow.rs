// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! An element in ten limbs of 26 and 25 bits in turn, for a target whose widest
//! product has 64 bits.
//!
//! Limb `i` has the weight `2^⌈25.5·i⌉`. Two odd limbs lose half a bit each, so
//! their product counts twice. As `2^255 ≡ 19 (mod p)`, a product of limbs `i`
//! and `j` with `i + j ≥ 10` counts 19 times in column `i + j − 10`.
//!
//! An element has *slack* `k` when an even limb is below `k·(2^26 + 2^14)` and
//! an odd one below `k·(2^25 + 2^14)`. A product, a square and a decoded
//! element have slack 1. The sum of two elements has the sum of their slacks.
//! A difference has the slack of its first operand plus 2, and its second
//! operand must have slack 1. The slacks of the operands of a product may
//! multiply to 28: the largest column, the first, is then below
//! `28·(4 + 5·38 + 4·76)·2^50·(1 + 2^-9) < 2^64`.

/// The low 26 and the low 25 bits of a word.
const EVEN: u64 = (1 << 26) - 1;
const ODD: u64 = (1 << 25) - 1;

#[derive(Clone, Copy)]
pub(crate) struct Element([u32; 10]);

/// Carries ten columns of a product into an element of slack 1.
#[inline]
#[expect(
    clippy::cast_possible_truncation,
    reason = "a mask leaves at most 26 bits, and a carry adds at most 13 bits"
)]
const fn carry(mut c: [u64; 10]) -> Element {
    // Two chains of five steps. The second ends in the limb where the first
    // began.
    c[1] += c[0] >> 26;
    c[6] += c[5] >> 25;
    c[2] += c[1] >> 25;
    c[7] += c[6] >> 26;
    c[3] += c[2] >> 26;
    c[8] += c[7] >> 25;
    c[4] += c[3] >> 25;
    c[9] += c[8] >> 26;
    let fifth = (c[5] & ODD) + (c[4] >> 26);
    let first = (c[0] & EVEN) + 19 * (c[9] >> 25);
    Element([
        (first & EVEN) as u32,
        ((c[1] & ODD) + (first >> 26)) as u32,
        (c[2] & EVEN) as u32,
        (c[3] & ODD) as u32,
        (c[4] & EVEN) as u32,
        (fifth & ODD) as u32,
        ((c[6] & EVEN) + (fifth >> 25)) as u32,
        (c[7] & ODD) as u32,
        (c[8] & EVEN) as u32,
        (c[9] & ODD) as u32,
    ])
}

/// The bit at which limb `i` starts.
const fn offset(i: usize) -> usize {
    (51 * i).div_ceil(2)
}

/// The number of bits that limb `i` has: 26 or 25.
const fn width(i: usize) -> usize {
    26 - i % 2
}

/// The limbs as words, whose products have room.
#[inline]
const fn widened(limbs: [u32; 10]) -> [u64; 10] {
    let mut words = [0; 10];
    let mut i = 0;
    while i < 10 {
        words[i] = limbs[i] as u64;
        i += 1;
    }
    words
}

impl Element {
    pub(crate) const ZERO: Self = Self::small(0);
    pub(crate) const ONE: Self = Self::small(1);

    /// A number below `2^26`.
    pub(crate) const fn small(value: u32) -> Self {
        let mut limbs = [0; 10];
        limbs[0] = value;
        Self(limbs)
    }

    /// The number in four little-endian words. Bit 255 is left out.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the mask leaves at most 26 bits"
    )]
    pub(crate) const fn from_words(w: [u64; 4]) -> Self {
        let mut limbs = [0; 10];
        let mut i = 0;
        while i < 10 {
            let (word, shift) = (offset(i) / 64, offset(i) % 64);
            let mut bits = w[word] >> shift;
            if shift + width(i) > 64 {
                bits |= w[word + 1] << (64 - shift);
            }
            limbs[i] = (bits & ((1 << width(i)) - 1)) as u32;
            i += 1;
        }
        Self(limbs)
    }

    /// The one representative below `p`, in four little-endian words.
    pub(crate) const fn to_words(self) -> [u64; 4] {
        // One pass of carries leaves a value below 2p.
        let mut a = self.0;
        let mut i = 0;
        while i < 9 {
            a[i + 1] += a[i] >> width(i);
            a[i] &= (1 << width(i)) - 1;
            i += 1;
        }
        a[0] += 19 * (a[9] >> 25);
        a[9] &= (1 << 25) - 1;
        // The value is at least p exactly when adding 19 reaches 2^255. Then
        // adding 19 and leaving out bit 255 subtracts p.
        let mut over = 19;
        i = 0;
        while i < 10 {
            over = (a[i] + over) >> width(i);
            i += 1;
        }
        let mut moved = 19 * over;
        let mut words = [0; 4];
        i = 0;
        while i < 10 {
            let limb = a[i] + moved;
            moved = limb >> width(i);
            let bits = (limb & ((1 << width(i)) - 1)) as u64;
            let (word, shift) = (offset(i) / 64, offset(i) % 64);
            words[word] |= bits << shift;
            if shift + width(i) > 64 {
                words[word + 1] |= bits >> (64 - shift);
            }
            i += 1;
        }
        words
    }

    #[inline]
    pub(crate) const fn add(self, other: Self) -> Self {
        let mut limbs = self.0;
        let mut i = 0;
        while i < 10 {
            limbs[i] += other.0[i];
            i += 1;
        }
        Self(limbs)
    }

    /// Adds `2p`, whose limbs are at least those of `other`, and subtracts.
    #[inline]
    pub(crate) const fn sub(self, other: Self) -> Self {
        let mut limbs = self.0;
        limbs[0] += (1 << 27) - 38 - other.0[0];
        let mut i = 1;
        while i < 10 {
            limbs[i] += (2 << width(i)) - 2 - other.0[i];
            i += 1;
        }
        Self(limbs)
    }

    /// In the names of the words, `n` stands for 19 times a limb of the second
    /// operand, and `d` for twice one of the first, where both are odd.
    #[inline]
    #[expect(
        clippy::too_many_lines,
        reason = "ten columns of ten products, which a loop hides from a constant evaluation"
    )]
    pub(crate) const fn mul(self, other: Self) -> Self {
        let [a0, a1, a2, a3, a4, a5, a6, a7, a8, a9] = widened(self.0);
        let [b0, b1, b2, b3, b4, b5, b6, b7, b8, b9] = widened(other.0);
        let (d1, d3, d5, d7, d9) = (2 * a1, 2 * a3, 2 * a5, 2 * a7, 2 * a9);
        let (n1, n2, n3, n4, n5, n6, n7, n8, n9) = (
            19 * b1,
            19 * b2,
            19 * b3,
            19 * b4,
            19 * b5,
            19 * b6,
            19 * b7,
            19 * b8,
            19 * b9,
        );
        carry([
            a0 * b0
                + d1 * n9
                + a2 * n8
                + d3 * n7
                + a4 * n6
                + d5 * n5
                + a6 * n4
                + d7 * n3
                + a8 * n2
                + d9 * n1,
            a0 * b1
                + a1 * b0
                + a2 * n9
                + a3 * n8
                + a4 * n7
                + a5 * n6
                + a6 * n5
                + a7 * n4
                + a8 * n3
                + a9 * n2,
            a0 * b2
                + d1 * b1
                + a2 * b0
                + d3 * n9
                + a4 * n8
                + d5 * n7
                + a6 * n6
                + d7 * n5
                + a8 * n4
                + d9 * n3,
            a0 * b3
                + a1 * b2
                + a2 * b1
                + a3 * b0
                + a4 * n9
                + a5 * n8
                + a6 * n7
                + a7 * n6
                + a8 * n5
                + a9 * n4,
            a0 * b4
                + d1 * b3
                + a2 * b2
                + d3 * b1
                + a4 * b0
                + d5 * n9
                + a6 * n8
                + d7 * n7
                + a8 * n6
                + d9 * n5,
            a0 * b5
                + a1 * b4
                + a2 * b3
                + a3 * b2
                + a4 * b1
                + a5 * b0
                + a6 * n9
                + a7 * n8
                + a8 * n7
                + a9 * n6,
            a0 * b6
                + d1 * b5
                + a2 * b4
                + d3 * b3
                + a4 * b2
                + d5 * b1
                + a6 * b0
                + d7 * n9
                + a8 * n8
                + d9 * n7,
            a0 * b7
                + a1 * b6
                + a2 * b5
                + a3 * b4
                + a4 * b3
                + a5 * b2
                + a6 * b1
                + a7 * b0
                + a8 * n9
                + a9 * n8,
            a0 * b8
                + d1 * b7
                + a2 * b6
                + d3 * b5
                + a4 * b4
                + d5 * b3
                + a6 * b2
                + d7 * b1
                + a8 * b0
                + d9 * n9,
            a0 * b9
                + a1 * b8
                + a2 * b7
                + a3 * b6
                + a4 * b5
                + a5 * b4
                + a6 * b3
                + a7 * b2
                + a8 * b1
                + a9 * b0,
        ])
    }

    /// The columns of `self.mul(self)` with equal products joined. In the names
    /// of the words, `d` and `q` stand for twice and four times a limb and `n` for
    /// 19 times one.
    #[inline]
    pub(crate) const fn square(self) -> Self {
        let [a0, a1, a2, a3, a4, a5, a6, a7, a8, a9] = widened(self.0);
        let (d0, d1, d2, d3, d4, d5, d6, d7, d8, d9) = (
            2 * a0,
            2 * a1,
            2 * a2,
            2 * a3,
            2 * a4,
            2 * a5,
            2 * a6,
            2 * a7,
            2 * a8,
            2 * a9,
        );
        let (q1, q3, q5, q7) = (4 * a1, 4 * a3, 4 * a5, 4 * a7);
        let (n5, n6, n7, n8, n9) = (19 * a5, 19 * a6, 19 * a7, 19 * a8, 19 * a9);
        carry([
            a0 * a0 + q1 * n9 + d2 * n8 + q3 * n7 + d4 * n6 + d5 * n5,
            d0 * a1 + d2 * n9 + d3 * n8 + d4 * n7 + d5 * n6,
            d0 * a2 + d1 * a1 + q3 * n9 + d4 * n8 + q5 * n7 + a6 * n6,
            d0 * a3 + d1 * a2 + d4 * n9 + d5 * n8 + d6 * n7,
            d0 * a4 + q1 * a3 + a2 * a2 + q5 * n9 + d6 * n8 + d7 * n7,
            d0 * a5 + d1 * a4 + d2 * a3 + d6 * n9 + d7 * n8,
            d0 * a6 + q1 * a5 + d2 * a4 + d3 * a3 + q7 * n9 + a8 * n8,
            d0 * a7 + d1 * a6 + d2 * a5 + d3 * a4 + d8 * n9,
            d0 * a8 + q1 * a7 + d2 * a6 + q3 * a5 + a4 * a4 + d9 * n9,
            d0 * a9 + d1 * a8 + d2 * a7 + d3 * a6 + d4 * a5,
        ])
    }

    /// The product with a number below `2^20`.
    #[inline]
    pub(crate) const fn scale(self, factor: u32) -> Self {
        let mut columns = [0; 10];
        let mut i = 0;
        while i < 10 {
            columns[i] = self.0[i] as u64 * factor as u64;
            i += 1;
        }
        carry(columns)
    }

    /// Combines the limbs of two elements, one pair at a time.
    #[inline]
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a caller joins with masks and bitwise operators, which widen no limb"
    )]
    pub(crate) fn zip(self, other: Self, mut join: impl FnMut(u64, u64) -> u64) -> Self {
        let mut limbs = self.0;
        for (limb, other) in limbs.iter_mut().zip(other.0) {
            *limb = join(u64::from(*limb), u64::from(other)) as u32;
        }
        Self(limbs)
    }
}
