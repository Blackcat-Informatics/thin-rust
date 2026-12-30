// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! `u₁·G + u₂·Q` for the public values of a verification. Its time shows them.
//!
//! Each scalar is written in digits that are odd or zero, with zeros between
//! them, and the two share their doublings. Where the curve has an
//! endomorphism, each splits in two halves of about 129 bits, which halves the
//! doublings.

use crate::curve::{Curve, Endomorphism};
use crate::limbs::{self, BITS, Limb, Limbs, N};
use crate::modular::{Element, Modulus};
use crate::point::{Affine, Jacobian};
use crate::table::ODD_WIDTH;

/// The bits of a digit of the scalar of `Q`.
const WIDTH: usize = 5;
/// A scalar of 256 bits has at most one digit more.
const LENGTH: usize = 258;

/// The digits of `k`, lowest first: each zero or odd and below `2^(width−1)` in
/// size, and at least `width − 1` zeros after each that is not.
fn digits(k: &Limbs, width: usize) -> [i8; LENGTH] {
    let bit = |at: usize| {
        if at < 256 {
            i32::from(limbs::bit(k, at))
        } else {
            0
        }
    };
    let mut out = [0; LENGTH];
    let mut carry = 0;
    let mut at = 0;
    while at < LENGTH {
        if bit(at) == carry {
            at += 1;
            continue;
        }
        let mut value = carry;
        for i in 0..width {
            value += bit(at + i) << i;
        }
        carry = i32::from(value >= 1 << (width - 1));
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a digit is below 2^(width−1) in size, and the width is at most 8"
        )]
        let digit = (value - (carry << width)) as i8;
        out[at] = digit;
        at += width;
    }
    out
}

/// A scalar as `±magnitude`.
#[derive(Clone, Copy)]
struct Part {
    magnitude: Limbs,
    negative: bool,
}

/// The part of the lesser size that is congruent to `value`.
fn part<M: Modulus>(value: Element<M>) -> Part {
    let value = value.value();
    let negative = limbs::below(&limbs::half(&M::M), &value) == 1;
    Part {
        magnitude: if negative {
            limbs::sub(&M::M, &value).0
        } else {
            value
        },
        negative,
    }
}

/// `k·g / 2^383`, to the nearest integer.
fn scaled(k: &Limbs, g: &Limbs) -> Limbs {
    let product = limbs::mul_wide(k, g);
    let at = |i: usize| -> Limb { if i < 2 * N { product[i] } else { 0 } };
    // The bits from 383 on, of which the lowest is bit 382 of the rounding.
    let (first, shift) = (382 / BITS, 382 % BITS);
    let mut out = limbs::ZERO;
    for (i, limb) in out.iter_mut().enumerate() {
        *limb = at(first + i) >> shift | at(first + i + 1) << (BITS - shift);
    }
    limbs::half(&limbs::add(&out, &limbs::ONE).0)
}

/// `k₁` and `k₂` with `k = k₁ + k₂·λ` modulo the order.
pub(crate) fn split<C: Curve>(k: &Limbs, map: &Endomorphism<C>) -> [(Limbs, bool); 2] {
    let c1 = Element::<C::Order>::new(&scaled(k, &map.g1));
    let c2 = Element::<C::Order>::new(&scaled(k, &map.g2));
    let second = c1.mul(map.minus_b1).add(c2.mul(map.minus_b2));
    let first = Element::new(k).sub(second.mul(map.lambda));
    [first, second].map(|value| {
        let Part {
            magnitude,
            negative,
        } = part(value);
        (magnitude, negative)
    })
}

/// The digits of a scalar, or of its two halves.
fn strings<C: Curve>(k: &Limbs, width: usize) -> [Option<[i8; LENGTH]>; 2] {
    match C::ENDOMORPHISM {
        Some(map) => split(k, &map).map(|(magnitude, negative)| {
            let mut out = digits(&magnitude, width);
            if negative {
                for digit in &mut out {
                    *digit = -*digit;
                }
            }
            Some(out)
        }),
        None => [Some(digits(k, width)), None],
    }
}

/// `u1·G + u2·q`.
pub(crate) fn mul_double<C: Curve>(u1: &Limbs, u2: &Limbs, q: &Affine<C>) -> Jacobian<C> {
    let of_g = strings::<C>(u1, ODD_WIDTH);
    let of_q = strings::<C>(u2, WIDTH);

    // q, 3·q, 5·q and so on, and their images.
    let mut odd = [Jacobian::from_affine(q); 1 << (WIDTH - 2)];
    let twice = odd[0].double();
    for i in 1..odd.len() {
        odd[i] = odd[i - 1].add(&twice);
    }
    let beta = C::ENDOMORPHISM.map(|map| map.beta);
    let mapped = beta.map(|beta| {
        odd.map(|point| Jacobian {
            x: point.x.mul(beta),
            ..point
        })
    });

    // The doublings begin at the highest digit of all the strings.
    let length = of_g
        .iter()
        .chain(&of_q)
        .flatten()
        .filter_map(|digits| digits.iter().rposition(|digit| *digit != 0))
        .max()
        .map_or(0, |highest| highest + 1);
    let mut sum = Jacobian::IDENTITY;
    for at in (0..length).rev() {
        sum = sum.double();
        for (string, beta) in of_g.iter().zip([None, beta]) {
            let Some(digit) = string.map(|digits| digits[at]).filter(|digit| *digit != 0) else {
                continue;
            };
            let mut point = C::ODD[usize::from(digit.unsigned_abs() / 2)];
            if let Some(beta) = beta {
                point.x = point.x.mul(beta);
            }
            if digit < 0 {
                point.y = point.y.neg();
            }
            sum = sum.add_affine(&point);
        }
        for (string, table) in of_q.iter().zip([Some(&odd), mapped.as_ref()]) {
            let Some(digit) = string.map(|digits| digits[at]).filter(|digit| *digit != 0) else {
                continue;
            };
            let Some(table) = table else { continue };
            let mut point = table[usize::from(digit.unsigned_abs() / 2)];
            if digit < 0 {
                point.y = point.y.neg();
            }
            sum = sum.add(&point);
        }
    }
    sum
}
