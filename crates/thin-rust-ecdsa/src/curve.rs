// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! What the two curves `y² = x³ + a·x + b` differ in.

use crate::modular::{Element, Modulus};
use crate::point::Affine;
use crate::table::{Comb, Odd};

pub(crate) trait Curve: Copy + 'static {
    /// The prime of the field.
    type Field: Modulus;
    /// The order of the group, which is prime.
    type Order: Modulus;
    /// Whether `a` is `−3`. It is zero otherwise.
    const A_IS_MINUS_THREE: bool;
    const B: Element<Self::Field>;
    /// The base point.
    const G: Affine<Self>;
    /// The multiples of the base point for a secret scalar.
    const COMB: &'static Comb<Self>;
    /// The odd multiples of the base point for a public scalar.
    const ODD: &'static Odd<Self>;
    /// The map that halves the doublings of a verification, where the curve has one.
    const ENDOMORPHISM: Option<Endomorphism<Self>>;
}

/// The map `(x, y) → (β·x, y)`, which multiplies a point by `λ`, and the short
/// vectors `(a, b)` with `a + b·λ = 0` modulo the order, as the constants that
/// split a scalar.
#[derive(Clone, Copy)]
pub(crate) struct Endomorphism<C: Curve> {
    pub(crate) beta: Element<C::Field>,
    pub(crate) lambda: Element<C::Order>,
    /// `−b` of the first and of the second vector.
    pub(crate) minus_b1: Element<C::Order>,
    pub(crate) minus_b2: Element<C::Order>,
    /// `b` of the second vector and `−b` of the first, each times `2^383` and
    /// divided by the order, to the nearest integer.
    pub(crate) g1: crate::limbs::Limbs,
    pub(crate) g2: crate::limbs::Limbs,
}
