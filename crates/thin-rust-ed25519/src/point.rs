// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Points of the twisted Edwards curve `−x² + y² = 1 + d·x²·y²`.
//!
//! The formulas are those of Hisil, Wong, Carter and Dawson, "Twisted Edwards
//! Curves Revisited" (2008), for `a = −1` in extended coordinates, as RFC 8032,
//! section 5.1.4 states them. As −1 is a square and `d` is not, they hold for
//! every pair of points, equal points and the neutral point included.
//!
//! An addition and a doubling both end with four factors `E`, `F`, `G` and `H`,
//! from which `X = E·F`, `Y = G·H`, `Z = F·G` and `T = E·H`. A doubling reads no
//! `T`, so a step before one leaves that product out.
//!
//! The comments give the slack of an element, by the documentation of the field
//! modules. Coordinates and the parts of an addend have slack 1 unless a
//! comment states another.

#![expect(
    clippy::inline_always,
    reason = "a call passes whole points through memory, which measures slower"
)]

use crate::field::{D, Element, ROOT_OF_MINUS_ONE, bytes, words};

/// A point `(X/Z, Y/Z)` with `T = X·Y/Z`.
#[derive(Clone, Copy)]
pub(crate) struct Extended {
    x: Element,
    y: Element,
    z: Element,
    t: Element,
}

/// A point `(X/Z, Y/Z)`.
#[derive(Clone, Copy)]
pub(crate) struct Projective {
    x: Element,
    y: Element,
    z: Element,
}

/// The four factors in which an addition or a doubling ends.
#[derive(Clone, Copy)]
pub(crate) struct Factors {
    e: Element,
    f: Element,
    g: Element,
    h: Element,
}

/// What an addition needs of its second point: `Y + X` (slack 2), `Y − X`
/// (slack 3), `2d·T` and `Z`.
#[derive(Clone, Copy)]
pub(crate) struct Addend {
    sum: Element,
    difference: Element,
    twist: Element,
    z: Element,
}

/// The addend of a point with `Z = 1`: `y + x`, `y − x` and `2d·x·y`. The twist
/// may have slack 2.
#[derive(Clone, Copy)]
pub(crate) struct AffineAddend {
    pub(crate) sum: Element,
    pub(crate) difference: Element,
    pub(crate) twist: Element,
}

const TWICE_D: Element = D.scale(2);

impl Factors {
    #[inline(always)]
    pub(crate) const fn extended(self) -> Extended {
        Extended {
            x: self.e.mul(self.f),
            y: self.g.mul(self.h),
            z: self.g.mul(self.f),
            t: self.e.mul(self.h),
        }
    }

    #[inline(always)]
    pub(crate) const fn projective(self) -> Projective {
        Projective {
            x: self.e.mul(self.f),
            y: self.g.mul(self.h),
            z: self.g.mul(self.f),
        }
    }

    /// The factors for a twist of the other sign, which `F` and `G` alone hold.
    #[inline(always)]
    const fn with_negative_twist(self) -> Self {
        Self {
            e: self.e,
            f: self.g,
            g: self.f,
            h: self.h,
        }
    }
}

impl Projective {
    pub(crate) const NEUTRAL: Self = Self {
        x: Element::ZERO,
        y: Element::ONE,
        z: Element::ONE,
    };

    /// `H = X² + Y²`, `E = H − (X + Y)²`, `G = X² − Y²` and `F = 2·Z² + G`.
    #[inline(always)]
    pub(crate) const fn double(self) -> Factors {
        let xx = self.x.square();
        let yy = self.y.square();
        let zz = self.z.square();
        let h = xx.add(yy); // slack 2
        let g = xx.sub(yy); // slack 3
        Factors {
            e: h.sub(self.x.add(self.y).square()), // slack 4
            f: zz.add(zz).add(g),                  // slack 5
            g,
            h,
        }
    }

    /// The encoding of RFC 8032, section 5.1.2.
    pub(crate) const fn encode(self) -> [u8; 32] {
        let inverse = self.z.invert();
        encode_affine(self.x.mul(inverse), self.y.mul(inverse))
    }

    /// The `u` of the point on the curve of X25519, `(Z + Y)/(Z − Y)`, by the
    /// map of RFC 7748, section 4.1.
    pub(crate) const fn montgomery_u(self) -> Element {
        self.z.add(self.y).mul(self.z.sub(self.y).invert())
    }
}

impl Extended {
    pub(crate) const NEUTRAL: Self = Self {
        x: Element::ZERO,
        y: Element::ONE,
        z: Element::ONE,
        t: Element::ZERO,
    };

    #[inline(always)]
    pub(crate) const fn projective(self) -> Projective {
        Projective {
            x: self.x,
            y: self.y,
            z: self.z,
        }
    }

    #[inline(always)]
    pub(crate) const fn addend(self) -> Addend {
        Addend {
            sum: self.y.add(self.x),
            difference: self.y.sub(self.x),
            twist: self.t.mul(TWICE_D),
            z: self.z,
        }
    }

    /// The addend of the point with `Z = 1`, given the inverse of `Z`.
    pub(crate) const fn affine_addend(self, inverse: Element) -> AffineAddend {
        let x = self.x.mul(inverse);
        let y = self.y.mul(inverse);
        AffineAddend {
            sum: y.add(x).scale(1),
            difference: y.sub(x).scale(1),
            twist: x.mul(y).mul(TWICE_D),
        }
    }

    pub(crate) const fn z(self) -> Element {
        self.z
    }

    #[inline(always)]
    pub(crate) const fn add(self, other: Addend) -> Factors {
        let zz = self.z.mul(other.z);
        self.join(other.sum, other.difference, other.twist, zz.add(zz))
    }

    /// Adds the inverse of `other`, of which `x` and `T` have the other sign.
    #[inline(always)]
    pub(crate) const fn subtract(self, other: Addend) -> Factors {
        let zz = self.z.mul(other.z);
        self.join(other.difference, other.sum, other.twist, zz.add(zz))
            .with_negative_twist()
    }

    #[inline(always)]
    pub(crate) const fn add_affine(self, other: AffineAddend) -> Factors {
        let twice_z = self.z.add(self.z);
        self.join(other.sum, other.difference, other.twist, twice_z)
    }

    #[inline(always)]
    pub(crate) const fn subtract_affine(self, other: AffineAddend) -> Factors {
        let twice_z = self.z.add(self.z);
        self.join(other.difference, other.sum, other.twist, twice_z)
            .with_negative_twist()
    }

    /// An addition, given `2·Z₁·Z₂` with slack 2.
    #[inline(always)]
    const fn join(
        self,
        sum: Element,
        difference: Element,
        twist: Element,
        twice_zz: Element,
    ) -> Factors {
        let a = self.y.sub(self.x).mul(difference);
        let b = self.y.add(self.x).mul(sum);
        let c = self.t.mul(twist);
        Factors {
            e: b.sub(a),        // slack 3
            f: twice_zz.sub(c), // slack 4
            g: twice_zz.add(c), // slack 3
            h: b.add(a),        // slack 2
        }
    }

    /// The point with this `y` below `p` whose `x` has the low bit `parity`.
    const fn from_y_public(y: Element, parity: u64) -> Option<Self> {
        let yy = y.square();
        let u = yy.sub(Element::ONE);
        let v = yy.mul(D).add(Element::ONE);
        let Some(mut x) = Element::root_of_quotient_public(u, v) else {
            return None;
        };
        if x.parity() != parity {
            if x.is_zero_public() {
                return None;
            }
            x = Element::ZERO.sub(x).scale(1);
        }
        Some(Self {
            x,
            y,
            z: Element::ONE,
            t: x.mul(y),
        })
    }

    /// The point of RFC 8032, section 5.1.3, or nothing where `encoded` is not
    /// the encoding of one. `Z` is 1.
    pub(crate) const fn decode_public(encoded: &[u8; 32]) -> Option<Self> {
        let mut y = words(encoded);
        let parity = y[3] >> 63;
        y[3] &= P[3];
        if y[0] >= P[0] && y[1] & y[2] == u64::MAX && y[3] == P[3] {
            return None;
        }
        Self::from_y_public(Element::from_words(y), parity)
    }

    /// The same point with `Z = 1`.
    pub(crate) const fn normalized(self) -> Self {
        let inverse = self.z.invert();
        let x = self.x.mul(inverse);
        let y = self.y.mul(inverse);
        Self {
            x,
            y,
            z: Element::ONE,
            t: x.mul(y),
        }
    }

    /// The encoding of a point with `Z = 1`.
    pub(crate) const fn encode_normalized(self) -> [u8; 32] {
        encode_affine(self.x, self.y)
    }
}

/// `y` in 255 bits and the low bit of `x` above it.
const fn encode_affine(x: Element, y: Element) -> [u8; 32] {
    let mut words = y.to_words();
    words[3] |= x.parity() << 63;
    bytes(words)
}

/// The prime `p = 2^255 − 19` in little-endian words.
const P: [u64; 4] = [0_u64.wrapping_sub(19), u64::MAX, u64::MAX, u64::MAX >> 1];

/// The base point, of which `y` is 4/5 and `x` is even.
pub(crate) const BASE: Extended =
    Extended::from_y_public(Element::small(4).mul(Element::small(5).invert()), 0)
        .expect("4/5 is the y of a point");

/// Every 255-bit number that is the `y` of a point of small order, modulo `p`.
///
/// The points whose order divides 8 have:
///
/// * order 1 and 2: `x = 0` and `y = ±1`;
/// * order 4: twice the point is `(0, −1)`, so `y = 0`;
/// * order 8: twice the point has `y = 0`. By the doubling formula that `y` is
///   `(x² + y²)/(1 − d·x²·y²)`, so `x² = −y²`, and the equation of the curve
///   becomes `d·y⁴ + 2·y² − 1 = 0`. Its roots are `y² = (−1 ± √(1 + d))/d`.
///   Their product `−1/d` is not a square, so just one of them is.
///
/// The numbers `p` and `p + 1` stand for 0 and 1. No other of the values has a
/// second form below `2^255`.
const SMALL_ORDER_Y: [[u64; 4]; 7] = {
    let one = Element::ONE;
    let root = Element::root_of_quotient_public(one.add(D), one).expect("1 + d is a square");
    let y = match Element::root_of_quotient_public(root.sub(one), D) {
        Some(y) => y,
        // −1 is a square, so the root of (√(1 + d) + 1)/d leads to the other.
        None => Element::root_of_quotient_public(root.add(one), D)
            .expect("one of the two is a square")
            .mul(ROOT_OF_MINUS_ONE),
    };
    [
        [0; 4],
        one.to_words(),
        Element::ZERO.sub(one).to_words(),
        P,
        [P[0] + 1, P[1], P[2], P[3]],
        y.to_words(),
        Element::ZERO.sub(y).to_words(),
    ]
};

/// Whether the 32 bytes encode a point of small order, with either sign bit and
/// also where the encoding is not canonical. These are 14 strings.
pub(crate) fn has_small_order(encoded: &[u8; 32]) -> bool {
    let mut y = words(encoded);
    y[3] &= P[3];
    SMALL_ORDER_Y.contains(&y)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::oracle::{self, Number, add_mod, mul_mod, p, pow_mod, reduce, small, sub_mod};
    use std::vec::Vec;

    /// The coordinates `x` and `y`, by plain products.
    fn affine(point: Projective) -> (Number, Number) {
        // The tests of the field compare this inverse with plain arithmetic.
        let inverse = point.z.invert().to_words();
        let part = |element: Element| mul_mod(element.to_words(), inverse, p());
        (part(point.x), part(point.y))
    }

    /// The law of the curve: `x = (x₁y₂ + y₁x₂)/(1 + d·x₁x₂y₁y₂)` and
    /// `y = (y₁y₂ + x₁x₂)/(1 − d·x₁x₂y₁y₂)`, compared without a division.
    fn is_sum(a: (Number, Number), b: (Number, Number), sum: (Number, Number)) -> bool {
        let m = |a, b| mul_mod(a, b, p());
        let xx = m(a.0, b.0);
        let yy = m(a.1, b.1);
        let twist = m(D.to_words(), m(xx, yy));
        let plus = add_mod(small(1), twist, p());
        let minus = sub_mod(small(1), twist, p());
        m(sum.0, plus) == add_mod(m(a.0, b.1), m(a.1, b.0), p())
            && m(sum.1, minus) == add_mod(yy, xx, p())
    }

    #[test]
    fn the_base_point_is_the_one_that_the_standards_print() {
        let (x, y) = affine(BASE.projective());
        assert_eq!(mul_mod(y, small(5), p()), small(4));
        assert_eq!(
            x,
            oracle::decimal(
                "15112221349535400772501151409588531511454012693041857206046113283949847762202"
            )
        );
        assert_eq!(
            y,
            oracle::decimal(
                "46316835694926478169428394003475163141307993866256225615783033603165251855960"
            )
        );
        assert_eq!(BASE.projective().montgomery_u().to_words(), small(9));
    }

    fn is_neutral(point: Projective) -> bool {
        point.encode() == Extended::NEUTRAL.encode_normalized()
    }

    /// The eight points of small order, found among the 14 strings of
    /// `SMALL_ORDER_Y`.
    pub(crate) fn torsion() -> Vec<Extended> {
        let strings = SMALL_ORDER_Y
            .iter()
            .flat_map(|&y| [0, 1 << 63].map(|sign| bytes([y[0], y[1], y[2], y[3] | sign])));
        strings
            .inspect(|string| assert!(has_small_order(string)))
            .filter_map(|string| Extended::decode_public(&string))
            .collect()
    }

    #[test]
    fn eight_points_have_small_order_and_the_list_has_them_all() {
        let points = torsion();
        // The other six strings are not canonical.
        assert_eq!(points.len(), 8);
        let mut orders = Vec::new();
        for (i, point) in points.iter().enumerate() {
            let same = |other: &Extended| other.encode_normalized() == point.encode_normalized();
            assert_eq!(points.iter().position(same), Some(i));
            let mut order = 1;
            let mut multiple = point.projective();
            while !is_neutral(multiple) {
                let twice = multiple.double().projective();
                assert!(is_sum(affine(multiple), affine(multiple), affine(twice)));
                (multiple, order) = (twice, order * 2);
            }
            orders.push(order);
        }
        orders.sort_unstable();
        // The group of order 8 is cyclic, so it has no further element.
        assert_eq!(orders, [1, 2, 4, 4, 8, 8, 8, 8]);
        assert!(!has_small_order(&BASE.encode_normalized()));
    }

    #[test]
    fn additions_and_doublings_follow_the_law_of_the_curve() {
        let mut points = torsion();
        let mut point = BASE;
        for torsion in torsion() {
            point = point.projective().double().extended();
            points.push(point);
            points.push(point.add(torsion.addend()).extended());
        }
        for a in &points {
            let left = affine(a.projective());
            let doubled = affine(a.projective().double().projective());
            assert!(is_sum(left, left, doubled));
            for b in &points {
                let right = affine(b.projective());
                let sum = affine(a.add(b.addend()).projective());
                assert!(is_sum(left, right, sum));
                let flat = b.affine_addend(b.z.invert());
                assert_eq!(affine(a.add_affine(flat).projective()), sum);
                // The T of a sum enters the next one.
                let next = a.add(b.addend()).extended().add_affine(flat);
                assert!(is_sum(sum, right, affine(next.projective())));

                let less = affine(a.subtract(b.addend()).projective());
                assert!(is_sum(less, right, left));
                assert_eq!(affine(a.subtract_affine(flat).projective()), less);
            }
        }
    }

    #[test]
    fn decoding_takes_every_canonical_encoding_and_nothing_else() {
        let mut found = 0;
        for y in oracle::numbers(30, 7) {
            let encoded = bytes(y);
            let mut low = y;
            low[3] &= u64::MAX >> 1;
            let parity = y[3] >> 63;
            // −x² + y² = 1 + d·x²·y², so x² = (y² − 1)/(d·y² + 1).
            let yy = mul_mod(low, low, p());
            let u = sub_mod(yy, small(1), p());
            let v = add_mod(mul_mod(yy, D.to_words(), p()), small(1), p());
            let half = [(p()[0] - 1) >> 1 | 1 << 63, u64::MAX, u64::MAX, p()[3] >> 1];
            let is_square = pow_mod(mul_mod(u, v, p()), half, p()) == small(1);
            let zero = u == oracle::ZERO;
            let expected = oracle::less(low, p()) && (is_square || zero && parity == 0);

            let decoded = Extended::decode_public(&encoded);
            assert_eq!(decoded.is_some(), expected, "{y:x?}");
            if let Some(point) = decoded {
                let (x, y) = affine(point.projective());
                assert_eq!((y, x[0] & 1), (reduce(&low, p()), parity));
                assert_eq!(mul_mod(mul_mod(x, x, p()), v, p()), u);
                assert_eq!(point.t.to_words(), mul_mod(x, y, p()));
                assert_eq!(point.encode_normalized(), encoded);
                found += 1;
            }
        }
        assert!(found > 10);
    }
}
