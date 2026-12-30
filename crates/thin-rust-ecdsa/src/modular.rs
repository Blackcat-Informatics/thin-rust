// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The integers modulo the primes of the two curves: the field and the order of
//! each.
//!
//! All four primes lie between `2^255` and `2^256`. Three are reduced by
//! Montgomery's method, which keeps a number `a` as `a·2^256`. The prime of the
//! field of P-256 is `−1` modulo `2^64`, so that the factor of each of its
//! steps is the limb that the step removes, and its limbs of zero and of all
//! ones cost little. The prime of the field of secp256k1 is `2^256 − c` for a
//! `c` of 33 bits, so that `2^256` is `c` and the upper half of a product folds
//! onto the lower one. No function branches on a value, except
//! [`Element::pow`] on its exponent, which is public.

use core::marker::PhantomData;

use crate::limbs::{self, BITS, Limb, Limbs, N, adc, mac, mask};

/// A prime between `2^255` and `2^256` and the way to reduce by it.
pub(crate) trait Modulus: Copy + 'static {
    /// The prime.
    const M: Limbs;
    /// Whether the prime is reduced by folding instead of Montgomery's method.
    const FOLD: bool;
    /// `2^256 − M`, which is `2^256` modulo `M`.
    const C: Limbs = limbs::sub(&limbs::ZERO, &Self::M).0;
    /// `−1/M` modulo the limb.
    const N0: Limb = negated_inverse(Self::M[0]);
    /// The form of one.
    const ONE: Limbs = if Self::FOLD { limbs::ONE } else { Self::C };
    /// `2^512` modulo `M`, whose Montgomery product with `a` is the form of `a`.
    const R2: Limbs = {
        let mut value = Self::C;
        let mut i = 0;
        while i < 256 {
            value = add_modulo(&value, &value, &Self::M);
            i += 1;
        }
        value
    };
}

/// `−1/m` modulo the limb, for an odd `m`, by Newton's iteration: each round
/// doubles the number of correct bits, of which `m` itself has three.
const fn negated_inverse(m: Limb) -> Limb {
    let mut inverse = m;
    let mut i = 0;
    while i < 5 {
        inverse = inverse.wrapping_mul((2 as Limb).wrapping_sub(m.wrapping_mul(inverse)));
        i += 1;
    }
    inverse.wrapping_neg()
}

/// The value of `a + top·2^256`, which is below `2·m`, modulo `m`.
#[inline]
const fn reduce_once(a: &Limbs, top: Limb, m: &Limbs) -> Limbs {
    let (less, borrow) = limbs::sub(a, m);
    // `a` stays only if the difference borrows and no bit stands above it.
    limbs::select(&less, a, mask(borrow & (top ^ 1)))
}

#[inline]
const fn add_modulo(a: &Limbs, b: &Limbs, m: &Limbs) -> Limbs {
    let (sum, carry) = limbs::add(a, b);
    reduce_once(&sum, carry, m)
}

/// Montgomery's reduction: `t/2^256` modulo `M`, for `t` below `M·2^256`.
#[inline]
const fn montgomery<M: Modulus>(mut t: [Limb; 2 * N]) -> Limbs {
    let mut top = 0;
    let mut i = 0;
    while i < N {
        // Adding this multiple of `M` makes the limb `i` zero.
        let factor = t[i].wrapping_mul(M::N0);
        let mut carry = 0;
        let mut j = 0;
        while j < N {
            (t[i + j], carry) = mac(t[i + j], factor, M::M[j], carry);
            j += 1;
        }
        (t[i + N], top) = adc(t[i + N], carry, top);
        i += 1;
    }
    let mut high = limbs::ZERO;
    let mut i = 0;
    while i < N {
        high[i] = t[i + N];
        i += 1;
    }
    reduce_once(&high, top, &M::M)
}

/// The number of limbs up to the highest one that is not zero.
const fn length(a: &Limbs) -> usize {
    let mut length = N;
    while length > 0 && a[length - 1] == 0 {
        length -= 1;
    }
    length
}

/// `t` modulo `M` by folding: `low + high·2^256` is `low + high·c`.
#[inline]
const fn fold<M: Modulus>(t: [Limb; 2 * N]) -> Limbs {
    let k = const { length(&M::C) };
    // The lower half and the upper half times `c`, which has `k` limbs more.
    let mut sum = [0; 2 * N];
    let mut i = 0;
    while i < N {
        sum[i] = t[i];
        i += 1;
    }
    let mut j = 0;
    while j < k {
        let mut carry = 0;
        let mut i = 0;
        while i < N {
            (sum[i + j], carry) = mac(sum[i + j], t[N + i], M::C[j], carry);
            i += 1;
        }
        sum[N + j] = carry;
        j += 1;
    }
    // Those `k` limbs times `c` again, which fits below `2^256`.
    let mut out = limbs::ZERO;
    let mut i = 0;
    while i < N {
        out[i] = sum[i];
        i += 1;
    }
    let mut over = 0;
    let mut j = 0;
    while j < k {
        let mut carry = 0;
        let mut i = 0;
        while i < k {
            (out[i + j], carry) = mac(out[i + j], sum[N + i], M::C[j], carry);
            i += 1;
        }
        let mut i = j + k;
        while i < N {
            (out[i], carry) = adc(out[i], carry, 0);
            i += 1;
        }
        over |= carry;
        j += 1;
    }
    // A carry out of 256 bits leaves a small number, to which `c` adds once.
    let correction = limbs::select(&limbs::ZERO, &M::C, mask(over));
    let out = limbs::add(&out, &correction).0;
    reduce_once(&out, 0, &M::M)
}

/// A number modulo `M`, always below `M`, in the form that the reduction takes.
#[derive(Clone, Copy)]
pub(crate) struct Element<M: Modulus>(Limbs, PhantomData<M>);

impl<M: Modulus> Element<M> {
    pub(crate) const ZERO: Self = Self(limbs::ZERO, PhantomData);
    pub(crate) const ONE: Self = Self(M::ONE, PhantomData);

    /// The number `value`, which may be any of 256 bits.
    #[inline]
    pub(crate) const fn new(value: &Limbs) -> Self {
        let reduced = reduce_once(value, 0, &M::M);
        if M::FOLD {
            Self(reduced, PhantomData)
        } else {
            Self(reduced, PhantomData).mul(Self(M::R2, PhantomData))
        }
    }

    /// The representative below `M`.
    #[inline]
    pub(crate) const fn value(self) -> Limbs {
        if M::FOLD {
            self.0
        } else {
            let mut wide = [0; 2 * N];
            let mut i = 0;
            while i < N {
                wide[i] = self.0[i];
                i += 1;
            }
            montgomery::<M>(wide)
        }
    }

    #[inline]
    const fn reduce(wide: [Limb; 2 * N]) -> Self {
        if M::FOLD {
            Self(fold::<M>(wide), PhantomData)
        } else {
            Self(montgomery::<M>(wide), PhantomData)
        }
    }

    #[inline]
    pub(crate) const fn add(self, other: Self) -> Self {
        Self(add_modulo(&self.0, &other.0, &M::M), PhantomData)
    }

    #[inline]
    pub(crate) const fn double(self) -> Self {
        self.add(self)
    }

    #[inline]
    pub(crate) const fn sub(self, other: Self) -> Self {
        let (difference, borrow) = limbs::sub(&self.0, &other.0);
        let correction = limbs::select(&limbs::ZERO, &M::M, mask(borrow));
        Self(limbs::add(&difference, &correction).0, PhantomData)
    }

    #[inline]
    pub(crate) const fn neg(self) -> Self {
        Self::ZERO.sub(self)
    }

    #[inline]
    pub(crate) const fn mul(self, other: Self) -> Self {
        Self::reduce(limbs::mul_wide(&self.0, &other.0))
    }

    #[inline]
    pub(crate) const fn square(self) -> Self {
        Self::reduce(limbs::square_wide(&self.0))
    }

    /// One if the number is zero and zero otherwise.
    #[inline]
    pub(crate) const fn zero_bit(self) -> Limb {
        limbs::is_zero(&self.0)
    }

    #[inline]
    pub(crate) const fn is_zero_public(self) -> bool {
        self.zero_bit() == 1
    }

    /// Whether two numbers that are both public are equal.
    #[inline]
    pub(crate) const fn equals_public(self, other: Self) -> bool {
        self.sub(other).is_zero_public()
    }

    /// `other` where `mask` has every bit, and `self` where it has none.
    #[inline]
    pub(crate) const fn select(self, other: Self, mask: Limb) -> Self {
        Self(limbs::select(&self.0, &other.0, mask), PhantomData)
    }

    /// The limbs of `self` where `mask` has every bit, joined to those of `into`.
    #[inline]
    pub(crate) fn union_masked(&mut self, from: &Self, mask: Limb) {
        for (into, from) in self.0.iter_mut().zip(from.0) {
            *into |= from & mask;
        }
    }

    /// The power to a public exponent, by windows of up to five bits that end
    /// in a one. The exponent decides the time and `self` does not.
    #[inline(never)]
    pub(crate) const fn pow(self, exponent: &Limbs) -> Self {
        // `self`, its cube, its fifth power and so on up to the 31st.
        let mut odd = [self; 16];
        let square = self.square();
        let mut i = 1;
        while i < 16 {
            odd[i] = odd[i - 1].mul(square);
            i += 1;
        }
        let mut out = Self::ONE;
        let mut at = 256;
        while at > 0 {
            if limbs::bit(exponent, at - 1) == 0 {
                out = out.square();
                at -= 1;
                continue;
            }
            let mut low = at.saturating_sub(5);
            while limbs::bit(exponent, low) == 0 {
                low += 1;
            }
            let mut window = 0;
            while at > low {
                at -= 1;
                window = window << 1 | limbs::bit(exponent, at) as usize;
                out = out.square();
            }
            out = out.mul(odd[window / 2]);
        }
        out
    }

    /// The inverse, and zero for zero: the power `M − 2`.
    pub(crate) const fn invert(self) -> Self {
        let mut two = limbs::ONE;
        two[0] = 2;
        self.pow(&limbs::sub(&M::M, &two).0)
    }

    /// A square root, for a prime that is 3 modulo 4, if `self` has one: the
    /// power `(M + 1)/4`.
    pub(crate) const fn sqrt_public(self) -> Option<Self> {
        const { assert!(M::M[0] & 3 == 3 && BITS > 2) };
        let exponent = limbs::add(&limbs::half(&limbs::half(&M::M)), &limbs::ONE).0;
        let root = self.pow(&exponent);
        if root.square().equals_public(self) {
            Some(root)
        } else {
            None
        }
    }
}
