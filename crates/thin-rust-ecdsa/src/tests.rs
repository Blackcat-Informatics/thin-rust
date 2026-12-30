// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The arithmetic against plain references: long division for the numbers and
//! the affine sum of the school for the points.

#![expect(
    clippy::many_single_char_names,
    reason = "the names are those of the specification"
)]

extern crate std;

use std::vec::Vec;

use crate::curve::Curve;
use crate::ecdsa::{public_point, verify};
use crate::error::VerifyError;
use crate::fixed_base::mul_base;
use crate::limbs::{self, BITS, Limb, Limbs, N};
use crate::modular::{Element, Modulus};
use crate::p256::{self, P256};
use crate::point::{Affine, Jacobian, Projective, curve_side};
use crate::secp256k1::{self, Secp256k1};
use crate::variable_time::{mul_double, split};

/// `a·b` modulo `m`, one bit of the product after the other.
fn product(a: &Limbs, b: &Limbs, m: &Limbs) -> Limbs {
    let wide = limbs::mul_wide(a, b);
    let mut rest = limbs::ZERO;
    for at in (0..2 * N * BITS).rev() {
        let (mut twice, over) = limbs::add(&rest, &rest);
        twice[0] |= wide[at / BITS] >> (at % BITS) & 1;
        let (less, borrow) = limbs::sub(&twice, m);
        rest = if over == 1 || borrow == 0 {
            less
        } else {
            twice
        };
    }
    rest
}

fn small(value: u8) -> Limbs {
    let mut out = limbs::ZERO;
    out[0] = Limb::from(value);
    out
}

fn minus(m: &Limbs, value: u8) -> Limbs {
    limbs::sub(m, &small(value)).0
}

/// A stream of numbers of 256 bits.
struct Stream(u64);

impl Stream {
    fn next(&mut self) -> Limbs {
        let mut bytes = [0; 32];
        for chunk in bytes.chunks_mut(8) {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            chunk.copy_from_slice(&(self.0 ^ self.0 >> 29).to_be_bytes());
        }
        limbs::from_bytes(&bytes)
    }
}

/// The ends of the range of `m`, numbers with long runs of ones and zeros, and
/// a few of the stream.
fn numbers(m: &Limbs) -> Vec<Limbs> {
    let c = limbs::sub(&limbs::ZERO, m).0;
    let mut high = limbs::ZERO;
    high[N - 1] = 1 << (BITS - 1);
    let mut low_limbs = [Limb::MAX; N];
    low_limbs[N - 1] = 0;
    let mut out = [
        limbs::ZERO,
        small(1),
        small(2),
        c,
        minus(&c, 1),
        high,
        low_limbs,
        limbs::half(m),
        minus(m, 2),
        minus(m, 1),
    ]
    .to_vec();
    let mut stream = Stream(1);
    out.extend((0..6).map(|_| {
        let value = stream.next();
        let (less, borrow) = limbs::sub(&value, m);
        if borrow == 0 { less } else { value }
    }));
    out
}

fn arithmetic_agrees<M: Modulus>() {
    let m = M::M;
    let numbers = numbers(&m);
    for a in &numbers {
        let x = Element::<M>::new(a);
        assert_eq!(x.value(), *a);
        assert_eq!(x.square().value(), product(a, a, &m));
        assert_eq!(x.neg().add(x).value(), limbs::ZERO);
        let inverse = x.invert().value();
        assert_eq!(product(a, &inverse, &m), small(u8::from(*a != limbs::ZERO)));
        for b in &numbers {
            let y = Element::<M>::new(b);
            assert_eq!(x.mul(y).value(), product(a, b, &m));
            let sum = x.add(y).value();
            assert_eq!(limbs::below(&sum, &m), 1);
            assert_eq!(Element::new(&sum).sub(y).value(), *a);
            // Both forms have the larger values of a sum as factors.
            assert_eq!(x.add(y).square().value(), product(&sum, &sum, &m));
        }
    }
    // A number of at least `m` is reduced.
    for above in [m, limbs::add(&m, &small(1)).0, [Limb::MAX; N]] {
        assert_eq!(Element::<M>::new(&above).value(), limbs::sub(&above, &m).0);
    }
}

#[test]
fn the_arithmetic_of_the_four_primes_agrees_with_long_division() {
    arithmetic_agrees::<p256::Field>();
    arithmetic_agrees::<p256::Order>();
    arithmetic_agrees::<secp256k1::Field>();
    arithmetic_agrees::<secp256k1::Order>();
}

#[test]
fn a_square_root_is_found_exactly_where_there_is_one() {
    fn check<M: Modulus>() {
        for a in numbers(&M::M) {
            let square = Element::<M>::new(&a).square();
            let root = square.sqrt_public().map(Element::value);
            let other = limbs::sub(&M::M, &a).0;
            assert!(root == Some(a) || root == Some(other));
            // −1 is no square, so the negative of a square is none.
            assert!(a == limbs::ZERO || square.neg().sqrt_public().is_none());
        }
    }
    check::<p256::Field>();
    check::<secp256k1::Field>();
}

/// The neutral point is `None`.
type Point<C> = Option<(Element<<C as Curve>::Field>, Element<<C as Curve>::Field>)>;

fn sum<C: Curve>(a: Point<C>, b: Point<C>) -> Point<C> {
    let (Some((x1, y1)), Some((x2, y2))) = (a, b) else {
        return a.or(b);
    };
    let slope = if x1.equals_public(x2) {
        if y1.add(y2).is_zero_public() {
            return None;
        }
        let mut top = x1.square().double().add(x1.square());
        if C::A_IS_MINUS_THREE {
            top = top.sub(Element::new(&small(3)));
        }
        top.mul(y1.double().invert())
    } else {
        y2.sub(y1).mul(x2.sub(x1).invert())
    };
    let x = slope.square().sub(x1).sub(x2);
    Some((x, slope.mul(x1.sub(x)).sub(y1)))
}

fn multiple<C: Curve>(k: &Limbs, point: Point<C>) -> Point<C> {
    let mut out = None;
    for at in (0..256).rev() {
        out = sum::<C>(out, out);
        if limbs::bit(k, at) == 1 {
            out = sum::<C>(out, point);
        }
    }
    out
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "the sum takes each point in this form"
)]
fn base<C: Curve>() -> Point<C> {
    Some((C::G.x, C::G.y))
}

fn values<C: Curve>(point: Point<C>) -> Option<(Limbs, Limbs)> {
    point.map(|(x, y)| (x.value(), y.value()))
}

fn of_jacobian<C: Curve>(point: &Jacobian<C>) -> Option<(Limbs, Limbs)> {
    if point.z.is_zero_public() {
        return None;
    }
    let inverse = point.z.invert();
    let squared = inverse.square();
    Some((
        point.x.mul(squared).value(),
        point.y.mul(squared).mul(inverse).value(),
    ))
}

fn of_projective<C: Curve>(point: &Projective<C>) -> Option<(Limbs, Limbs)> {
    let affine = point.to_affine();
    (!point.z.is_zero_public()).then(|| (affine.x.value(), affine.y.value()))
}

/// The base point lies on the curve and has the order that the standard states.
fn group_is_as_stated<C: Curve>() {
    assert!(C::G.y.square().equals_public(curve_side::<C>(C::G.x)));
    let n = <C::Order as Modulus>::M;
    assert_eq!(values::<C>(multiple::<C>(&n, base::<C>())), None);
}

/// Both tables and both kinds of formulas give the multiples that the affine
/// sum gives, the neutral point, doubling and the opposite point included.
fn multiples_agree<C: Curve>() {
    group_is_as_stated::<C>();
    let n = <C::Order as Modulus>::M;
    let top = limbs::half(&[Limb::MAX; N]);
    let mut stream = Stream(2);
    let mut scalars = [
        limbs::ZERO,
        small(1),
        small(2),
        small(8),
        small(9),
        small(16),
        limbs::half(&n),
        minus(&n, 1),
        minus(&n, 2),
        // Every digit at its largest.
        [Limb::MAX / 0xf * 8; N],
        top,
    ]
    .to_vec();
    scalars.extend((0..3).map(|_| stream.next()));
    for k in &scalars {
        if limbs::bit(k, 255) == 0 {
            let expected = values::<C>(multiple::<C>(k, base::<C>()));
            assert_eq!(of_projective(&mul_base::<C>(k)), expected);
        }
        let mut reduced = *k;
        if limbs::below(&reduced, &n) == 0 {
            reduced = limbs::sub(&reduced, &n).0;
        }
        if reduced != limbs::ZERO {
            let mut point = C::G;
            public_point::<C>(&reduced, &mut point);
            let expected = values::<C>(multiple::<C>(&reduced, base::<C>()));
            assert_eq!(Some((point.x.value(), point.y.value())), expected);
        }
    }
    // `u1·G + u2·q` for `q` of `G`, `−G` and `2·G` and for a point far from it.
    let far = multiple::<C>(&stream.next(), base::<C>());
    let negated = Some((C::G.x, C::G.y.neg()));
    for q in [
        base::<C>(),
        negated,
        sum::<C>(base::<C>(), base::<C>()),
        far,
    ] {
        let (x, y) = q.expect("a point other than the neutral one");
        for u1 in [limbs::ZERO, small(1), small(2), minus(&n, 1), stream.next()] {
            for u2 in [limbs::ZERO, small(1), small(2), minus(&n, 1), stream.next()] {
                let expected = sum::<C>(multiple::<C>(&u1, base::<C>()), multiple::<C>(&u2, q));
                let got = mul_double::<C>(&u1, &u2, &Affine { x, y });
                assert_eq!(of_jacobian(&got), values::<C>(expected));
            }
        }
    }
}

#[test]
fn the_multiples_of_p256_agree_with_the_affine_sum() {
    multiples_agree::<P256>();
}

#[test]
fn the_multiples_of_secp256k1_agree_with_the_affine_sum() {
    multiples_agree::<Secp256k1>();
}

/// The complete formulas take the neutral point, a double and the opposite
/// point with no case of their own.
#[test]
fn the_complete_formulas_have_no_exceptional_case() {
    fn check<C: Curve>() {
        let g = C::G;
        let negated = Affine {
            x: g.x,
            y: g.y.neg(),
        };
        let one = Projective::<C>::IDENTITY.add_affine(&g);
        assert_eq!(of_projective(&one), values::<C>(base::<C>()));
        let two = sum::<C>(base::<C>(), base::<C>());
        assert_eq!(of_projective(&one.add_affine(&g)), values::<C>(two));
        assert_eq!(of_projective(&one.double()), values::<C>(two));
        assert_eq!(of_projective(&one.add_affine(&negated)), None);
        let neutral = Projective::<C>::IDENTITY.double();
        assert_eq!(of_projective(&neutral), None);
        assert_eq!(
            of_projective(&neutral.add_affine(&g)),
            values::<C>(base::<C>())
        );
    }
    check::<P256>();
    check::<Secp256k1>();
}

/// The constants of the endomorphism are what their comment states, and the
/// halves of a scalar give it back and stay short.
#[test]
fn a_scalar_splits_into_short_halves() {
    let map = Secp256k1::ENDOMORPHISM.expect("secp256k1 has one");
    let n = <secp256k1::Order as Modulus>::M;
    let cube = |x: Element<secp256k1::Order>| x.square().mul(x);
    assert!(cube(map.lambda).equals_public(Element::ONE));
    assert!(!map.lambda.equals_public(Element::ONE));
    assert!(map.beta.square().mul(map.beta).equals_public(Element::ONE));
    assert!(!map.beta.equals_public(Element::ONE));
    assert_eq!(
        values::<Secp256k1>(multiple::<Secp256k1>(
            &map.lambda.value(),
            base::<Secp256k1>()
        )),
        Some((Secp256k1::G.x.mul(map.beta).value(), Secp256k1::G.y.value()))
    );
    // g = b·2^383/n to the nearest integer: `g·n` differs from `b·2^383` by at
    // most `n/2`.
    let b2 = map.minus_b2.neg().value();
    let minus_b1 = map.minus_b1.value();
    for (g, b) in [(map.g1, b2), (map.g2, minus_b1)] {
        let wide = limbs::mul_wide(&g, &n);
        let mut expected = [0; 2 * N];
        for at in 0..256 {
            if limbs::bit(&b, at) == 1 {
                let to = at + 383;
                expected[to / BITS] |= 1 << (to % BITS);
            }
        }
        let mut difference = [0; 2 * N];
        let mut borrow = 0;
        for i in 0..2 * N {
            (difference[i], borrow) = limbs::sbb(wide[i], expected[i], borrow);
        }
        if borrow == 1 {
            let mut carry = 1;
            for limb in &mut difference {
                (*limb, carry) = limbs::adc(!*limb, 0, carry);
            }
        }
        assert_eq!(difference[N..], [0; N]);
        let mut low = limbs::ZERO;
        low.copy_from_slice(&difference[..N]);
        assert_eq!(limbs::below(&limbs::half(&n), &low), 0);
    }
    let mut stream = Stream(3);
    let mut scalars = numbers(&n);
    scalars.extend((0..2000).map(|_| stream.next()));
    for k in scalars {
        let parts = split(&k, &map).map(|(magnitude, negative)| {
            for at in 129..256 {
                assert_eq!(limbs::bit(&magnitude, at), 0);
            }
            let value = Element::<secp256k1::Order>::new(&magnitude);
            if negative { value.neg() } else { value }
        });
        let joined = parts[0].add(parts[1].mul(map.lambda));
        assert!(joined.equals_public(Element::new(&k)));
    }
}

/// `r` is `x` modulo `n`, so a point whose `x` is `n` or more has the `r`
/// `x − n`. A signer cannot find one, so the signature is built backwards from
/// the point: `q = (s·R − e·G)/r`.
#[test]
fn a_point_with_x_of_at_least_the_order_is_accepted() {
    fn check<C: Curve>() {
        let n = <C::Order as Modulus>::M;
        let mut x = n;
        let y = loop {
            x = limbs::add(&x, &small(1)).0;
            if let Some(y) = curve_side::<C>(Element::new(&x)).sqrt_public() {
                break y;
            }
        };
        let point = Some((Element::new(&x), y));
        let r = limbs::sub(&x, &n).0;
        let s = small(5);
        let digest = [9; 32];
        let e = Element::<C::Order>::new(&limbs::from_bytes(&digest));
        let inverse = Element::<C::Order>::new(&r).invert();
        let of_point = Element::<C::Order>::new(&s).mul(inverse).value();
        let of_base = e.mul(inverse).neg().value();
        let (qx, qy) = sum::<C>(
            multiple::<C>(&of_point, point),
            multiple::<C>(&of_base, base::<C>()),
        )
        .expect("a point other than the neutral one");
        let q = Affine { x: qx, y: qy };
        let mut signature = [0; 64];
        signature[..32].copy_from_slice(&limbs::to_bytes(&r));
        signature[32..].copy_from_slice(&limbs::to_bytes(&s));
        assert_eq!(verify::<C>(&q, &digest, &signature, true), Ok(()));
        signature[31] ^= 1;
        assert_eq!(
            verify::<C>(&q, &digest, &signature, true),
            Err(VerifyError::Mismatch)
        );
    }
    check::<P256>();
    check::<Secp256k1>();
}
