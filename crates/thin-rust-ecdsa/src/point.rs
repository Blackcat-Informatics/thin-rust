// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Points of a curve, in three forms.
//!
//! - [`Affine`] `(x, y)`, which cannot hold the neutral point.
//! - [`Projective`] `(X : Y : Z)` with `x = X/Z` and `y = Y/Z`, for secret
//!   scalars. Its sum and double are the complete formulas of Renes, Costello
//!   and Batina (IACR ePrint 2015/1060), which have no exceptional case on a
//!   curve of prime order. Their comments count the steps as the paper does.
//! - [`Jacobian`] `(X, Y, Z)` with `x = X/Z²` and `y = Y/Z³`, for public
//!   values. It takes fewer products and branches on the exceptional cases.
//!   It also computes the tables, when the crate is compiled.

use crate::curve::Curve;
use crate::limbs::Limb;
use crate::modular::Element;

#[derive(Clone, Copy)]
pub(crate) struct Affine<C: Curve> {
    pub(crate) x: Element<C::Field>,
    pub(crate) y: Element<C::Field>,
}

/// `x³ + a·x + b`, which is `y²` for a point of the curve with that `x`.
pub(crate) const fn curve_side<C: Curve>(x: Element<C::Field>) -> Element<C::Field> {
    let mut side = x.square().mul(x).add(C::B);
    if C::A_IS_MINUS_THREE {
        side = side.sub(x.double().add(x));
    }
    side
}

#[derive(Clone, Copy)]
pub(crate) struct Projective<C: Curve> {
    pub(crate) x: Element<C::Field>,
    pub(crate) y: Element<C::Field>,
    pub(crate) z: Element<C::Field>,
}

impl<C: Curve> Projective<C> {
    /// The neutral point.
    pub(crate) const IDENTITY: Self = Self {
        x: Element::ZERO,
        y: Element::ONE,
        z: Element::ZERO,
    };

    /// `other` where `mask` has every bit, and `self` where it has none.
    pub(crate) const fn select(&self, other: &Self, mask: Limb) -> Self {
        Self {
            x: self.x.select(other.x, mask),
            y: self.y.select(other.y, mask),
            z: self.z.select(other.z, mask),
        }
    }

    /// The sum with a point other than the neutral one.
    #[inline(never)]
    pub(crate) fn add_affine(&self, other: &Affine<C>) -> Self {
        let (x1, y1, z1) = (self.x, self.y, self.z);
        let (x2, y2) = (other.x, other.y);
        if C::A_IS_MINUS_THREE {
            // Algorithm 5.
            let t0 = x1.mul(x2);
            let t1 = y1.mul(y2);
            let t3 = x2.add(y2).mul(x1.add(y1)).sub(t0.add(t1));
            let t4 = y2.mul(z1).add(y1);
            let y3 = x2.mul(z1).add(x1);
            // Steps 12 to 17.
            let x3 = y3.sub(C::B.mul(z1));
            let x3 = x3.add(x3.double());
            let z3 = t1.sub(x3);
            let x3 = t1.add(x3);
            // Steps 18 to 27.
            let t2 = z1.double().add(z1);
            let y3 = C::B.mul(y3).sub(t2).sub(t0);
            let y3 = y3.double().add(y3);
            let t0 = t0.double().add(t0).sub(t2);
            // Steps 28 to 36.
            Self {
                x: t3.mul(x3).sub(t4.mul(y3)),
                y: x3.mul(z3).add(t0.mul(y3)),
                z: t4.mul(z3).add(t3.mul(t0)),
            }
        } else {
            // Algorithm 8.
            let b3 = C::B.double().add(C::B);
            let t0 = x1.mul(x2);
            let t1 = y1.mul(y2);
            let t3 = x2.add(y2).mul(x1.add(y1)).sub(t0.add(t1));
            let t4 = y2.mul(z1).add(y1);
            let y3 = x2.mul(z1).add(x1);
            let t0 = t0.double().add(t0);
            let t2 = b3.mul(z1);
            let z3 = t1.add(t2);
            let t1 = t1.sub(t2);
            let y3 = b3.mul(y3);
            Self {
                x: t3.mul(t1).sub(t4.mul(y3)),
                y: t1.mul(z3).add(y3.mul(t0)),
                z: z3.mul(t4).add(t0.mul(t3)),
            }
        }
    }

    #[inline(never)]
    pub(crate) fn double(&self) -> Self {
        let (x, y, z) = (self.x, self.y, self.z);
        if C::A_IS_MINUS_THREE {
            // Algorithm 6.
            let t0 = x.square();
            let t1 = y.square();
            let t2 = z.square();
            let t3 = x.mul(y).double();
            let z3 = x.mul(z).double();
            // Steps 8 to 15.
            let y3 = C::B.mul(t2).sub(z3);
            let y3 = y3.double().add(y3);
            let x3 = t1.sub(y3);
            let y3 = x3.mul(t1.add(y3));
            let x3 = x3.mul(t3);
            // Steps 16 to 27.
            let t2 = t2.double().add(t2);
            let z3 = C::B.mul(z3).sub(t2).sub(t0);
            let z3 = z3.double().add(z3);
            let t0 = t0.double().add(t0).sub(t2);
            let y3 = y3.add(t0.mul(z3));
            // Steps 28 to 34.
            let t0 = y.mul(z).double();
            Self {
                x: x3.sub(t0.mul(z3)),
                y: y3,
                z: t0.mul(t1).double().double(),
            }
        } else {
            // Algorithm 9.
            let b3 = C::B.double().add(C::B);
            let t0 = y.square();
            let z3 = t0.double().double().double();
            let t1 = y.mul(z);
            let t2 = b3.mul(z.square());
            let x3 = t2.mul(z3);
            let y3 = t0.add(t2);
            let z3 = t1.mul(z3);
            let t0 = t0.sub(t2.double().add(t2));
            Self {
                x: t0.mul(x.mul(y)).double(),
                y: x3.add(t0.mul(y3)),
                z: z3,
            }
        }
    }

    /// The affine form. The neutral point, which has `Z` of zero, gives `(0, 0)`.
    pub(crate) fn to_affine(self) -> Affine<C> {
        let inverse = self.z.invert();
        Affine {
            x: self.x.mul(inverse),
            y: self.y.mul(inverse),
        }
    }
}

/// The neutral point has `Z` of zero.
#[derive(Clone, Copy)]
pub(crate) struct Jacobian<C: Curve> {
    pub(crate) x: Element<C::Field>,
    pub(crate) y: Element<C::Field>,
    pub(crate) z: Element<C::Field>,
}

impl<C: Curve> Jacobian<C> {
    pub(crate) const IDENTITY: Self = Self {
        x: Element::ONE,
        y: Element::ONE,
        z: Element::ZERO,
    };

    pub(crate) const fn from_affine(point: &Affine<C>) -> Self {
        Self {
            x: point.x,
            y: point.y,
            z: Element::ONE,
        }
    }

    /// The tangent has the slope `M/Z₃` with `M = 3·X² + a·Z⁴` and
    /// `Z₃ = 2·Y·Z`. With `S = 4·X·Y²`, `X₃ = M² − 2·S` and
    /// `Y₃ = M·(S − X₃) − 8·Y⁴`. No point has order two, and the neutral point
    /// keeps its `Z` of zero.
    pub(crate) const fn double(&self) -> Self {
        let m = if C::A_IS_MINUS_THREE {
            // 3·X² − 3·Z⁴ = 3·(X − Z²)·(X + Z²).
            let zz = self.z.square();
            let product = self.x.sub(zz).mul(self.x.add(zz));
            product.double().add(product)
        } else {
            let xx = self.x.square();
            xx.double().add(xx)
        };
        let yy = self.y.square();
        let s = self.x.mul(yy).double().double();
        let x = m.square().sub(s.double());
        Self {
            x,
            y: m.mul(s.sub(x)).sub(yy.square().double().double().double()),
            z: self.y.mul(self.z).double(),
        }
    }

    /// The sum, from the values of both points over the common denominator
    /// `Z₃ = Z₁·Z₂·H`: `U₁ = X₁·Z₂²`, `U₂ = X₂·Z₁²`, `S₁ = Y₁·Z₂³` and
    /// `S₂ = Y₂·Z₁³`. With `H = U₂ − U₁` and `R = S₂ − S₁` the slope is `R/Z₃`,
    /// `X₃ = R² − H³ − 2·U₁·H²` and `Y₃ = R·(U₁·H² − X₃) − S₁·H³`.
    pub(crate) const fn add(&self, other: &Self) -> Self {
        if self.z.is_zero_public() {
            return *other;
        }
        if other.z.is_zero_public() {
            return *self;
        }
        let z1z1 = self.z.square();
        let z2z2 = other.z.square();
        let u1 = self.x.mul(z2z2);
        let s1 = self.y.mul(z2z2).mul(other.z);
        let h = other.x.mul(z1z1).sub(u1);
        let r = other.y.mul(z1z1).mul(self.z).sub(s1);
        self.join(u1, s1, h, r, self.z.mul(other.z))
    }

    /// The sum with an affine point, for which `Z₂` is one.
    pub(crate) const fn add_affine(&self, other: &Affine<C>) -> Self {
        if self.z.is_zero_public() {
            return Self::from_affine(other);
        }
        let z1z1 = self.z.square();
        let h = other.x.mul(z1z1).sub(self.x);
        let r = other.y.mul(z1z1).mul(self.z).sub(self.y);
        self.join(self.x, self.y, h, r, self.z)
    }

    const fn join(
        &self,
        u1: Element<C::Field>,
        s1: Element<C::Field>,
        h: Element<C::Field>,
        r: Element<C::Field>,
        z1z2: Element<C::Field>,
    ) -> Self {
        if h.is_zero_public() {
            // The same `x`: the same point, or a point and its negative.
            return if r.is_zero_public() {
                self.double()
            } else {
                Self::IDENTITY
            };
        }
        let hh = h.square();
        let hhh = hh.mul(h);
        let v = u1.mul(hh);
        let x = r.square().sub(hhh).sub(v.double());
        Self {
            x,
            y: r.mul(v.sub(x)).sub(s1.mul(hhh)),
            z: z1z2.mul(h),
        }
    }
}
