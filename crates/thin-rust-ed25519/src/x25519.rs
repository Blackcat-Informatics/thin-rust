// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The function X25519.

use core::hint::black_box;

use crate::cover::covered;
use crate::field::{Element, bytes, words};
use crate::key::clamped;
use crate::multiply;

/// The coordinate `u = 9` of the base point.
const BASE_U: [u64; 4] = [9, 0, 0, 0];

/// The function X25519 of RFC 7748, section 5: the `u` of `scalar` times the
/// point with the `u` in `coordinate`.
///
/// `scalar` is any 32 secret random bytes. The function clears and sets the bits
/// that the RFC names. It leaves out the top bit of `coordinate` and takes a
/// value of `p` or above modulo `p`.
///
/// A public key is the result for the coordinate 9, which takes a shorter way.
/// The time depends on whether `coordinate` is 9, and it is written not to
/// depend on `scalar`.
///
/// **The result is all zeros where `coordinate` belongs to a point of small
/// order**, whatever the scalar. Another party can send such a coordinate. Refuse
/// a result of zeros where the protocol requires a contribution of both sides,
/// as section 6.1 describes. Hash the result with both public keys to derive a
/// key. Do not use it as one.
///
/// ```
/// use thin_rust_ed25519::x25519;
///
/// let mut base = [0; 32];
/// base[0] = 9;
/// let (ada, ben) = ([1; 32], [2; 32]);
/// let (ada_public, ben_public) = (x25519(&ada, &base), x25519(&ben, &base));
/// let shared = x25519(&ada, &ben_public);
/// assert_eq!(shared, x25519(&ben, &ada_public));
/// assert_ne!(shared, [0; 32]);
/// ```
#[must_use]
pub fn x25519(scalar: &[u8; 32], coordinate: &[u8; 32]) -> [u8; 32] {
    covered(|| multiple(scalar, coordinate))
}

#[inline(never)]
fn multiple(scalar: &[u8; 32], coordinate: &[u8; 32]) -> [u8; 32] {
    let scalar = clamped(scalar);
    let mut u = words(coordinate);
    u[3] &= u64::MAX >> 1;
    let result = if u == BASE_U {
        // The scalar is no multiple of the order: as 8 times a number below
        // 2^252 it would be 0 or at least 8·L > 2^255. So Z − Y is not zero.
        multiply::base(&scalar).projective().montgomery_u()
    } else {
        ladder(&scalar, Element::from_words(u))
    };
    bytes(result.to_words())
}

/// The ladder of RFC 7748, section 5, which holds the `u` of two points whose
/// difference is the input: `n` times the input and `n + 1` times it, for the
/// leading bits `n` of the scalar.
fn ladder(scalar: &[u64; 4], u: Element) -> Element {
    // Each pair is a fraction X/Z.
    let (mut x2, mut z2) = (Element::ONE, Element::ZERO);
    let (mut x3, mut z3) = (u, Element::ONE);
    let mut swapped = 0;
    for place in (0..255).rev() {
        let bit = scalar[place / 64] >> (place % 64) & 1;
        swap(swapped ^ bit, &mut x2, &mut x3);
        swap(swapped ^ bit, &mut z2, &mut z3);
        swapped = bit;

        let (sum2, difference2) = (x2.add(z2), x2.sub(z2));
        let (sum3, difference3) = (x3.add(z3), x3.sub(z3));
        let (square_sum, square_difference) = (sum2.square(), difference2.square());
        // Twice the first point.
        let four_xz = square_sum.sub(square_difference);
        x2 = square_sum.mul(square_difference);
        z2 = four_xz.mul(square_sum.add(four_xz.scale(121_665)));
        // The sum of both points, whose difference has the coordinate u.
        let (cross1, cross2) = (difference3.mul(sum2), sum3.mul(difference2));
        x3 = cross1.add(cross2).square();
        z3 = cross1.sub(cross2).square().mul(u);
    }
    swap(swapped, &mut x2, &mut x3);
    swap(swapped, &mut z2, &mut z3);
    x2.mul(z2.invert())
}

/// Exchanges the two elements when `bit` is 1, and reads and writes both in
/// either case.
#[inline]
fn swap(bit: u64, a: &mut Element, b: &mut Element) {
    let mask = black_box(0_u64.wrapping_sub(bit));
    (*a, *b) = (a.select(*b, mask), b.select(*a, mask));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::point::tests::torsion;

    /// The neutral point has no `u`. Its fraction is 0 here, which belongs to
    /// the point of order 2.
    #[test]
    fn every_point_of_small_order_gives_zeros() {
        for point in torsion() {
            let u = point.projective().montgomery_u();
            assert_eq!(x25519(&[0x55; 32], &bytes(u.to_words())), [0; 32]);
        }
    }
}
