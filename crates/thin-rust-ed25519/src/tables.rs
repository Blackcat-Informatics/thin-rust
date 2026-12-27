// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Multiples of the base point, computed at compile time.
//!
//! An addend holds 96 bytes in the wide form of the field and 120 in the narrow
//! one. [`WINDOWS`] therefore has 24 or 30 KiB, and [`ODD`] has 6 or 7.5 KiB.

use crate::field::Element;
use crate::point::{AffineAddend, BASE, Extended};

/// The multiples 1 to 8 of `256^i·B` in row `i`.
pub(crate) static WINDOWS: [[AffineAddend; 8]; 32] = {
    let mut rows = [[NOTHING; 8]; 32];
    let mut base = BASE;
    let mut i = 0;
    while i < 32 {
        rows[i] = affine(multiples(base, base));
        base = doubled(base, 8);
        i += 1;
    }
    rows
};

/// The number of odd multiples in a table for digits of [`ODD_WIDTH`] bits.
const ODD_LEN: usize = 1 << (ODD_WIDTH - 2);
pub(crate) const ODD_WIDTH: usize = 8;

/// The multiples 1, 3, 5 and so on of `B`.
pub(crate) static ODD: [AffineAddend; ODD_LEN] = affine(multiples(BASE, doubled(BASE, 1)));

/// The addend of the neutral point.
pub(crate) const NOTHING: AffineAddend = AffineAddend {
    sum: Element::ONE,
    difference: Element::ONE,
    twist: Element::ZERO,
};

/// `2^times·point`.
const fn doubled(mut point: Extended, times: u32) -> Extended {
    let mut done = 0;
    while done < times {
        point = point.projective().double().extended();
        done += 1;
    }
    point
}

/// `first`, `first + step`, `first + 2·step` and so on.
const fn multiples<const N: usize>(first: Extended, step: Extended) -> [Extended; N] {
    let step = step.addend();
    let mut points = [first; N];
    let mut i = 1;
    while i < N {
        points[i] = points[i - 1].add(step).extended();
        i += 1;
    }
    points
}

/// Divides by each `Z` with one inversion: the inverse of a product, times all
/// factors but one, is the inverse of that one.
const fn affine<const N: usize>(points: [Extended; N]) -> [AffineAddend; N] {
    // The product of the `Z` before each point.
    let mut before = [Element::ONE; N];
    let mut product = Element::ONE;
    let mut i = 0;
    while i < N {
        before[i] = product;
        product = product.mul(points[i].z());
        i += 1;
    }
    let mut inverse = product.invert();
    let mut addends = [NOTHING; N];
    while i > 0 {
        i -= 1;
        addends[i] = points[i].affine_addend(inverse.mul(before[i]));
        inverse = inverse.mul(points[i].z());
    }
    addends
}
