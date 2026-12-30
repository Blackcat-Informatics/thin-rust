// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Multiples of the base point of each curve, computed when the crate is
//! compiled.
//!
//! For each curve the table of a secret scalar holds 256 points and that of a
//! public one 64, of 64 bytes each: 20 KiB together.

use crate::curve::Curve;
use crate::modular::Element;
use crate::point::{Affine, Jacobian};

/// The bits of a digit of a secret scalar.
pub(crate) const WINDOW: usize = 4;
/// A digit has its own table if its position is a multiple of this. The other
/// digits share one with the digit below them, `WINDOW` doublings apart.
pub(crate) const SPACING: usize = 2;
/// The number of digits of a scalar.
pub(crate) const DIGITS: usize = 256_usize.div_ceil(WINDOW);
const TABLES: usize = DIGITS.div_ceil(SPACING);
const ENTRIES: usize = 1 << (WINDOW - 1);

/// The multiples 1 to `2^(WINDOW−1)` of `2^(WINDOW·SPACING·i)·G` in row `i`.
pub(crate) type Comb<C> = [[Affine<C>; ENTRIES]; TABLES];

/// The bits of a digit of a public scalar of the base point.
pub(crate) const ODD_WIDTH: usize = 8;
/// The multiples 1, 3, 5 and so on of `G`.
pub(crate) type Odd<C> = [Affine<C>; 1 << (ODD_WIDTH - 2)];

#[expect(
    clippy::large_stack_arrays,
    reason = "evaluated when the crate is compiled, not on a stack"
)]
pub(crate) const fn comb<C: Curve>() -> Comb<C> {
    let mut points = [[Jacobian::IDENTITY; ENTRIES]; TABLES];
    let mut base = Jacobian::from_affine(&C::G);
    let mut i = 0;
    while i < TABLES {
        points[i][0] = base;
        let mut j = 1;
        while j < ENTRIES {
            points[i][j] = points[i][j - 1].add(&base);
            j += 1;
        }
        let mut done = 0;
        while done < WINDOW * SPACING {
            base = base.double();
            done += 1;
        }
        i += 1;
    }
    let flat = affine::<C, { TABLES * ENTRIES }>(flatten(&points));
    let mut rows = [[C::G; ENTRIES]; TABLES];
    let mut i = 0;
    while i < TABLES * ENTRIES {
        rows[i / ENTRIES][i % ENTRIES] = flat[i];
        i += 1;
    }
    rows
}

#[expect(
    clippy::large_stack_arrays,
    reason = "evaluated when the crate is compiled, not on a stack"
)]
const fn flatten<C: Curve>(
    rows: &[[Jacobian<C>; ENTRIES]; TABLES],
) -> [Jacobian<C>; TABLES * ENTRIES] {
    let mut flat = [Jacobian::IDENTITY; TABLES * ENTRIES];
    let mut i = 0;
    while i < TABLES * ENTRIES {
        flat[i] = rows[i / ENTRIES][i % ENTRIES];
        i += 1;
    }
    flat
}

pub(crate) const fn odd<C: Curve>() -> Odd<C> {
    let base = Jacobian::from_affine(&C::G);
    let step = base.double();
    let mut points = [base; 1 << (ODD_WIDTH - 2)];
    let mut i = 1;
    while i < points.len() {
        points[i] = points[i - 1].add(&step);
        i += 1;
    }
    affine(points)
}

/// Divides by each `Z` with one inversion: the inverse of a product, times all
/// factors but one, is the inverse of that one. No point is neutral.
const fn affine<C: Curve, const L: usize>(points: [Jacobian<C>; L]) -> [Affine<C>; L] {
    // The product of the `Z` before each point.
    let mut before = [Element::ONE; L];
    let mut product = Element::ONE;
    let mut i = 0;
    while i < L {
        before[i] = product;
        product = product.mul(points[i].z);
        i += 1;
    }
    let mut inverse = product.invert();
    let mut out = [C::G; L];
    while i > 0 {
        i -= 1;
        let z = inverse.mul(before[i]);
        let zz = z.square();
        out[i] = Affine {
            x: points[i].x.mul(zz),
            y: points[i].y.mul(zz).mul(z),
        };
        inverse = inverse.mul(points[i].z);
    }
    out
}
