// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The operations of both curves: FIPS 186-5, section 6.4, and SEC 1, sections
//! 2.3 and 4.1.
//!
//! A function that takes the scalar of a signing key or a nonce runs inside
//! [`covered`](thin_rust_stack::covered) at its caller.

#![expect(
    clippy::many_single_char_names,
    reason = "the names are those of the specification"
)]

use crate::curve::Curve;
use crate::error::{KeyError, VerifyError};
use crate::fixed_base::mul_base;
use crate::limbs::{self, Limb, Limbs, mask};
use crate::modular::{Element, Modulus};
use crate::nonce::Candidates;
use crate::point::{Affine, curve_side};
use crate::variable_time::mul_double;

/// Writes the scalar of `bytes` to `scalar` and says whether it is a key.
#[inline(never)]
pub(crate) fn scalar_of<C: Curve>(bytes: &[u8; 32], scalar: &mut Limbs) -> Limb {
    *scalar = limbs::from_bytes(bytes);
    limbs::in_range(scalar, &<C::Order as Modulus>::M)
}

/// The scalar of the lesser of `k` and `n − k`, both multiples of which have the
/// same `x`, and every bit if it is the second. The scalar is below `2^255`, as
/// [`mul_base`] requires.
fn lesser<C: Curve>(k: &Limbs) -> (Limbs, Limb) {
    let n = <C::Order as Modulus>::M;
    let negated = mask(limbs::below(&limbs::half(&n), k));
    (limbs::select(k, &limbs::sub(&n, k).0, negated), negated)
}

/// Writes the point `d·G`.
#[inline(never)]
pub(crate) fn public_point<C: Curve>(d: &Limbs, out: &mut Affine<C>) {
    let (scalar, negated) = lesser::<C>(d);
    let point = mul_base::<C>(&scalar).to_affine();
    *out = Affine {
        x: point.x,
        y: point.y.select(point.y.neg(), negated),
    };
}

/// Writes `r ‖ s` of `digest` under `d`, with the lower of the two values of
/// `s`.
///
/// The nonce is the first candidate of RFC 6979 that lies between 1 and `n − 1`
/// and gives neither `r` nor `s` of zero. [`Candidates::choose`] derives a fixed
/// number of candidates, so the time does not show how many are out of range. A
/// second round runs only where none of them serves or `r` or `s` is zero, with a
/// chance below `2^−127`. Its time shows that this happened, and the nonces it
/// refused are never used.
#[inline(never)]
pub(crate) fn sign<C: Curve>(d: &Limbs, digest: &[u8; 32], signature: &mut [u8; 64]) {
    let n = <C::Order as Modulus>::M;
    let e = Element::<C::Order>::new(&limbs::from_bytes(digest));
    let mut candidates = Candidates::new(&limbs::to_bytes(d), &limbs::to_bytes(&e.value()));
    loop {
        let (k, found) = candidates.choose(&n);
        if found == 0 {
            candidates.refuse();
            continue;
        }
        // `n − k` in place of `k` gives the same `r` and the negative `s`, so
        // the normalization of `s` gives the same signature.
        let (k, _) = lesser::<C>(&k);
        let point = mul_base::<C>(&k).to_affine();
        let r = Element::<C::Order>::new(&point.x.value());
        let product = r.mul(Element::new(d));
        let s = Element::new(&k).invert().mul(e.add(product));
        if r.zero_bit() | s.zero_bit() == 1 {
            candidates.refuse();
            continue;
        }
        let s = s.value();
        let high = mask(limbs::below(&limbs::half(&n), &s));
        let s = limbs::select(&s, &limbs::sub(&n, &s).0, high);
        signature[..32].copy_from_slice(&limbs::to_bytes(&r.value()));
        signature[32..].copy_from_slice(&limbs::to_bytes(&s));
        return;
    }
}

/// Splits a signature into `r` and `s` and checks their ranges.
fn parts<C: Curve>(signature: &[u8; 64]) -> Result<(Limbs, Limbs), VerifyError> {
    let (halves, _) = signature.as_chunks::<32>();
    let r = limbs::from_bytes(&halves[0]);
    let s = limbs::from_bytes(&halves[1]);
    let n = <C::Order as Modulus>::M;
    if limbs::in_range(&r, &n) == 0 {
        return Err(VerifyError::ROutOfRange);
    }
    if limbs::in_range(&s, &n) == 0 {
        return Err(VerifyError::SOutOfRange);
    }
    Ok((r, s))
}

/// FIPS 186-5, section 6.4.2. With `low` it first refuses `s` above half the
/// order.
pub(crate) fn verify<C: Curve>(
    q: &Affine<C>,
    digest: &[u8; 32],
    signature: &[u8; 64],
    low: bool,
) -> Result<(), VerifyError> {
    let n = <C::Order as Modulus>::M;
    let (r, s) = parts::<C>(signature)?;
    if low && limbs::below(&limbs::half(&n), &s) == 1 {
        return Err(VerifyError::HighS);
    }
    let e = Element::<C::Order>::new(&limbs::from_bytes(digest));
    let w = Element::<C::Order>::new(&s).invert();
    let u1 = e.mul(w).value();
    let u2 = Element::new(&r).mul(w).value();
    let point = mul_double(&u1, &u2, q);
    if point.z.is_zero_public() {
        return Err(VerifyError::Mismatch);
    }
    // `x = X/Z²` is `r` modulo `n` if it is `r` or `r + n`, without an inversion.
    let zz = point.z.square();
    let p = <C::Field as Modulus>::M;
    let is = |x: &Limbs| point.x.equals_public(Element::new(x).mul(zz));
    let (next, carry) = limbs::add(&r, &n);
    if is(&r) || (carry == 0 && limbs::below(&next, &p) == 1 && is(&next)) {
        Ok(())
    } else {
        Err(VerifyError::Mismatch)
    }
}

/// The number of bytes of a compressed public key.
pub(crate) const COMPRESSED: usize = 33;

/// SEC 1, section 2.3.4, for the compressed form.
pub(crate) fn decompress<C: Curve>(bytes: &[u8]) -> Result<Affine<C>, KeyError> {
    let Ok(bytes) = <&[u8; COMPRESSED]>::try_from(bytes) else {
        return Err(KeyError::InvalidLength {
            expected: COMPRESSED,
            actual: bytes.len(),
        });
    };
    let [prefix, rest @ ..] = bytes;
    if !matches!(prefix, 2 | 3) {
        return Err(KeyError::InvalidPrefix { prefix: *prefix });
    }
    let x = limbs::from_bytes(rest);
    if limbs::below(&x, &<C::Field as Modulus>::M) == 0 {
        return Err(KeyError::CoordinateOutOfRange);
    }
    let x = Element::new(&x);
    let y = curve_side::<C>(x)
        .sqrt_public()
        .ok_or(KeyError::NotOnCurve)?;
    // A point of odd order has no `y` of zero, so the two roots differ in parity.
    let other = y.value()[0] & 1 != crate::limbs::Limb::from(prefix & 1);
    Ok(Affine {
        x,
        y: if other { y.neg() } else { y },
    })
}

/// `x` and `y`, most significant byte first.
pub(crate) fn coordinates<C: Curve>(point: &Affine<C>) -> ([u8; 32], [u8; 32]) {
    (
        limbs::to_bytes(&point.x.value()),
        limbs::to_bytes(&point.y.value()),
    )
}

/// SEC 1, section 2.3.3, for the compressed form.
pub(crate) fn compress<C: Curve>(point: &Affine<C>) -> [u8; COMPRESSED] {
    let mut out = [0; COMPRESSED];
    out[0] = 2 | (point.y.value()[0] & 1) as u8;
    out[1..].copy_from_slice(&limbs::to_bytes(&point.x.value()));
    out
}
