// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! An element in four words of 64 bits, for a processor that multiplies two
//! words into 128 bits.
//!
//! The words are any number below `2^256` that is congruent to the element. As
//! `2^255 ≡ 19 (mod p)`, what lies above bit 255 counts 19 times below, and what
//! lies above bit 256 counts 38 times. Every function takes and gives the whole
//! range, so an operand has no bound to respect. The bounds that the narrow
//! form states hold for all callers and matter there alone.

#![expect(
    clippy::inline_always,
    reason = "a call passes elements through memory, which measures slower"
)]

#[derive(Clone, Copy)]
pub(crate) struct Element([u64; 4]);

/// Every bit of a word but the top one.
const BELOW_TOP: u64 = u64::MAX >> 1;

/// What `2^255` is modulo `p`, to be joined with a mask.
const NINETEEN: u64 = 19;

/// `a·b + c + d`, which fits in two words, as the lower and the upper one.
// `carrying_mul_add` and `carrying_add` do not run at compile time in stable
// Rust.
#[inline]
#[expect(
    clippy::cast_possible_truncation,
    reason = "splits a number of 128 bits into its two words"
)]
const fn multiply_add(a: u64, b: u64, c: u64, d: u64) -> (u64, u64) {
    let sum = a as u128 * b as u128 + c as u128 + d as u128;
    (sum as u64, (sum >> 64) as u64)
}

/// `a + b + carry` and its carry.
#[inline]
const fn add_carry(a: u64, b: u64, carry: bool) -> (u64, bool) {
    let (sum, first) = a.overflowing_add(b);
    let (sum, second) = sum.overflowing_add(carry as u64);
    (sum, first | second)
}

/// `a − b − borrow` and its borrow.
#[inline]
const fn sub_borrow(a: u64, b: u64, borrow: bool) -> (u64, bool) {
    let (rest, first) = a.overflowing_sub(b);
    let (rest, second) = rest.overflowing_sub(borrow as u64);
    (rest, first | second)
}

/// `low + above·2^256` for an `above` below `2^32`. The result is below
/// `2^255 + 19 + 38·above`: bit 255 goes, so the last addition has no carry
/// out. `above` is at most 1 after an addition, at most 38 after a product and
/// below the factor after [`Element::scale`].
#[inline(always)]
const fn fold(low: [u64; 4], above: u64) -> Element {
    let top = 0_u64.wrapping_sub(low[3] >> 63);
    let (r0, carry) = low[0].overflowing_add(38 * above + (top & NINETEEN));
    let (r1, carry) = low[1].overflowing_add(carry as u64);
    let (r2, carry) = low[2].overflowing_add(carry as u64);
    Element([r0, r1, r2, (low[3] & BELOW_TOP) + carry as u64])
}

impl Element {
    pub(crate) const ZERO: Self = Self::small(0);
    pub(crate) const ONE: Self = Self::small(1);

    /// A small number.
    pub(crate) const fn small(value: u32) -> Self {
        Self([value as u64, 0, 0, 0])
    }

    /// The number in four little-endian words. Bit 255 is left out.
    #[inline]
    pub(crate) const fn from_words(words: [u64; 4]) -> Self {
        Self([words[0], words[1], words[2], words[3] & BELOW_TOP])
    }

    /// The one representative below `p`, in four little-endian words.
    #[inline]
    pub(crate) const fn to_words(self) -> [u64; 4] {
        // Now the value is below 2^255 + 19, hence below 2p.
        let Self(r) = fold(self.0, 0);
        // It is at least p exactly when adding 19 reaches 2^255. Then adding 19
        // and leaving out bit 255 subtracts p.
        let (_, carry) = r[0].overflowing_add(19);
        let (_, carry) = r[1].overflowing_add(carry as u64);
        let (_, carry) = r[2].overflowing_add(carry as u64);
        let over = 0_u64.wrapping_sub((r[3] + carry as u64) >> 63);
        let (r0, carry) = r[0].overflowing_add(over & NINETEEN);
        let (r1, carry) = r[1].overflowing_add(carry as u64);
        let (r2, carry) = r[2].overflowing_add(carry as u64);
        [r0, r1, r2, (r[3] + carry as u64) & BELOW_TOP]
    }

    #[inline(always)]
    pub(crate) const fn add(self, other: Self) -> Self {
        let (a, b) = (self.0, other.0);
        let (r0, carry) = a[0].overflowing_add(b[0]);
        let (r1, carry) = add_carry(a[1], b[1], carry);
        let (r2, carry) = add_carry(a[2], b[2], carry);
        let (r3, carry) = add_carry(a[3], b[3], carry);
        fold([r0, r1, r2, r3], carry as u64)
    }

    /// A borrow took `2^256` too much, which is 38 too much. If taking 38
    /// borrows again, the words are close to `2^256`, and the second 38 cannot
    /// borrow.
    #[inline(always)]
    pub(crate) const fn sub(self, other: Self) -> Self {
        let (a, b) = (self.0, other.0);
        let (r0, borrow) = a[0].overflowing_sub(b[0]);
        let (r1, borrow) = sub_borrow(a[1], b[1], borrow);
        let (r2, borrow) = sub_borrow(a[2], b[2], borrow);
        let (r3, borrow) = sub_borrow(a[3], b[3], borrow);
        let (r0, borrow) = r0.overflowing_sub(38 * borrow as u64);
        let (r1, borrow) = r1.overflowing_sub(borrow as u64);
        let (r2, borrow) = r2.overflowing_sub(borrow as u64);
        let (r3, borrow) = r3.overflowing_sub(borrow as u64);
        Self([r0.wrapping_sub(38 * borrow as u64), r1, r2, r3])
    }

    #[inline(always)]
    pub(crate) const fn mul(self, other: Self) -> Self {
        let [a0, a1, a2, a3] = self.0;
        let [b0, b1, b2, b3] = other.0;
        let (t0, c) = multiply_add(a0, b0, 0, 0);
        let (t1, c) = multiply_add(a0, b1, c, 0);
        let (t2, c) = multiply_add(a0, b2, c, 0);
        let (t3, t4) = multiply_add(a0, b3, c, 0);

        let (t1, c) = multiply_add(a1, b0, t1, 0);
        let (t2, c) = multiply_add(a1, b1, t2, c);
        let (t3, c) = multiply_add(a1, b2, t3, c);
        let (t4, t5) = multiply_add(a1, b3, t4, c);

        let (t2, c) = multiply_add(a2, b0, t2, 0);
        let (t3, c) = multiply_add(a2, b1, t3, c);
        let (t4, c) = multiply_add(a2, b2, t4, c);
        let (t5, t6) = multiply_add(a2, b3, t5, c);

        let (t3, c) = multiply_add(a3, b0, t3, 0);
        let (t4, c) = multiply_add(a3, b1, t4, c);
        let (t5, c) = multiply_add(a3, b2, t5, c);
        let (t6, t7) = multiply_add(a3, b3, t6, c);

        let (r0, c) = multiply_add(t4, 38, t0, 0);
        let (r1, c) = multiply_add(t5, 38, t1, c);
        let (r2, c) = multiply_add(t6, 38, t2, c);
        let (r3, c) = multiply_add(t7, 38, t3, c);
        fold([r0, r1, r2, r3], c)
    }

    /// A form that makes each product of two unequal words once and doubles it
    /// has six multiplications less. The doubling and a longer chain of carries
    /// cost more than they save.
    #[inline(always)]
    pub(crate) const fn square(self) -> Self {
        self.mul(self)
    }

    /// The product with a small number.
    #[inline]
    pub(crate) const fn scale(self, factor: u32) -> Self {
        let a = self.0;
        let factor = factor as u64;
        let (r0, c) = multiply_add(a[0], factor, 0, 0);
        let (r1, c) = multiply_add(a[1], factor, c, 0);
        let (r2, c) = multiply_add(a[2], factor, c, 0);
        let (r3, c) = multiply_add(a[3], factor, c, 0);
        fold([r0, r1, r2, r3], c)
    }

    /// Combines the words of two elements, one pair at a time.
    #[inline]
    pub(crate) fn zip(self, other: Self, mut join: impl FnMut(u64, u64) -> u64) -> Self {
        let (a, b) = (self.0, other.0);
        Self(core::array::from_fn(|i| join(a[i], b[i])))
    }
}
