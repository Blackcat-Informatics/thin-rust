// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The multiple of the base point by a secret scalar.
//!
//! The scalar is written in digits of four bits from −8 to 8. A digit takes its
//! multiple from a table, read whole, and its sign turns `y`. No branch and no
//! address depends on a digit.

use crate::curve::Curve;
use crate::limbs::{BITS, Limb, Limbs, N, mask, zero_bit};
use crate::modular::Element;
use crate::point::{Affine, Projective};
use crate::table::{DIGITS, SPACING, WINDOW};

/// The digits of `k`, which is below `2^255`, lowest first.
fn digits(k: &Limbs) -> [i8; DIGITS] {
    let mut out = [0; DIGITS];
    let mut carry = 0;
    for (i, digit) in out.iter_mut().enumerate() {
        let at = i * WINDOW;
        let (limb, shift) = (at / BITS, at % BITS);
        let mut bits = k[limb] >> shift;
        if shift + WINDOW > BITS && limb + 1 < N {
            bits |= k[limb + 1] << (BITS - shift);
        }
        let value = (bits & ((1 << WINDOW) - 1)) as i32 + carry;
        // A value above half of the window takes one from the next digit.
        carry = (value + (1 << (WINDOW - 1)) - 1) >> WINDOW;
        #[expect(clippy::cast_possible_truncation, reason = "a digit lies from −8 to 8")]
        let signed = (value - (carry << WINDOW)) as i8;
        *digit = signed;
    }
    out
}

/// `k·G` for `k` below `2^255`.
pub(crate) fn mul_base<C: Curve>(k: &Limbs) -> Projective<C> {
    let digits = digits(k);
    let mut sum = Projective::IDENTITY;
    for offset in (0..SPACING).rev() {
        if offset + 1 < SPACING {
            for _ in 0..WINDOW {
                sum = sum.double();
            }
        }
        for (row, table) in C::COMB.iter().enumerate() {
            let at = row * SPACING + offset;
            if at >= DIGITS {
                break;
            }
            let digit = i32::from(digits[at]);
            let sign = digit >> 31;
            let size = ((digit ^ sign) - sign) as Limb;
            let entry = lookup(table, size);
            let y = entry.y.select(entry.y.neg(), mask((sign & 1) as Limb));
            let next = sum.add_affine(&Affine { x: entry.x, y });
            // A digit of zero adds nothing.
            sum = sum.select(&next, mask(zero_bit(size) ^ 1));
        }
    }
    sum
}

/// Entry `size − 1` of the table, and zeros for a `size` of zero. Every entry
/// is read.
#[inline(never)]
fn lookup<C: Curve>(table: &[Affine<C>], size: Limb) -> Affine<C> {
    let mut out = Affine {
        x: Element::ZERO,
        y: Element::ZERO,
    };
    for (entry, number) in table.iter().zip(1..) {
        let chosen = mask(zero_bit(size ^ number));
        out.x.union_masked(&entry.x, chosen);
        out.y.union_masked(&entry.y, chosen);
    }
    out
}
