// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Verification on a prime curve with `a = −3` whose integers have `N` limbs.
//!
//! Every value here is public: a key, a digest and a signature. The functions
//! branch on them and take variable time. Nothing here signs.
//!
//! A point `(X, Y, Z)` stands for `x = X/Z²` and `y = Y/Z³` on
//! `y² = x³ − 3x + b`, and the point at infinity has `Z = 0`. The comments
//! of the double and of the sum derive their formulas from the tangent and
//! the chord of that curve. The modules of the two curves of 256 bits keep
//! their own arithmetic of four fixed limbs, which also signs in constant
//! time; this one is generic in the count of limbs and only verifies.

#![expect(
    clippy::many_single_char_names,
    reason = "the names are those of the specification and of the formulas"
)]

use crate::error::{KeyError, VerifyError};
use crate::limbs::{BITS, Limb, adc, mac, sbb};

/// An unsigned integer of `N` limbs, least significant limb first.
pub(crate) type Int<const N: usize> = [Limb; N];

/// An odd modulus above one with the constants of Montgomery multiplication,
/// where `R` is two to the power of the bits of `N` limbs.
pub(crate) struct Modulus<const N: usize> {
    /// The modulus.
    m: Int<N>,
    /// The negated inverse of the modulus, modulo one limb.
    n0: Limb,
    /// `R` modulo the modulus: one in Montgomery form.
    one: Int<N>,
    /// `R²` modulo the modulus, which takes a value into Montgomery form.
    r2: Int<N>,
}

/// Whether `a` is below `b`.
const fn below<const N: usize>(a: &Int<N>, b: &Int<N>) -> bool {
    let mut i = N;
    while i > 0 {
        i -= 1;
        if a[i] != b[i] {
            return a[i] < b[i];
        }
    }
    false
}

/// Whether every limb of `a` is zero.
const fn is_zero<const N: usize>(a: &Int<N>) -> bool {
    let mut i = 0;
    while i < N {
        if a[i] != 0 {
            return false;
        }
        i += 1;
    }
    true
}

/// `a + b`, with the carry out.
const fn add<const N: usize>(a: &Int<N>, b: &Int<N>) -> (Int<N>, Limb) {
    let mut out = [0; N];
    let mut carry = 0;
    let mut i = 0;
    while i < N {
        (out[i], carry) = adc(a[i], b[i], carry);
        i += 1;
    }
    (out, carry)
}

/// `a − b`, with the borrow out.
const fn sub<const N: usize>(a: &Int<N>, b: &Int<N>) -> (Int<N>, Limb) {
    let mut out = [0; N];
    let mut borrow = 0;
    let mut i = 0;
    while i < N {
        (out[i], borrow) = sbb(a[i], b[i], borrow);
        i += 1;
    }
    (out, borrow)
}

/// Bit `at` of `a`, counted from the least significant.
const fn bit<const N: usize>(a: &Int<N>, at: usize) -> bool {
    (a[at / BITS] >> (at % BITS)) & 1 == 1
}

/// Whether `a` is `b`.
const fn same<const N: usize>(a: &Int<N>, b: &Int<N>) -> bool {
    let mut i = 0;
    while i < N {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

/// The bits of a digit of the factor of the base point.
const BASE_WIDTH: usize = 7;
/// The odd multiples of the base point that a curve holds: 1, 3 and so on.
const BASE_POINTS: usize = 1 << (BASE_WIDTH - 2);
/// The bits of a digit of the factor of a key.
const KEY_WIDTH: usize = 5;
/// The odd multiples of a key that a verification computes.
const KEY_POINTS: usize = 1 << (KEY_WIDTH - 2);
/// The digits of the longest factor: one more than the bits of the limbs of
/// the widest curve.
const DIGITS: usize = 577;

/// The digits of `k`, lowest first: each zero or odd and below `2^(width−1)` in
/// size, with at least `width − 1` zeros after each that is not. `k` is at most
/// the order of a curve, which leaves room in the limbs for the carry of a
/// negative digit.
#[expect(
    clippy::cast_possible_truncation,
    reason = "a digit is below 64 in size"
)]
fn digits<const N: usize>(k: &Int<N>, width: usize) -> [i8; DIGITS] {
    let mut out = [0; DIGITS];
    let mut k = *k;
    let mask: Limb = (1 << width) - 1;
    for digit in &mut out {
        if is_zero(&k) {
            break;
        }
        if k[0] & 1 == 1 {
            let low = k[0] & mask;
            // Taking the digit away leaves zeros in its place. A negative
            // digit is the low bits less `2^width`, which is added back.
            k[0] &= !mask;
            if low > mask / 2 {
                *digit = -((mask + 1 - low) as i8);
                let mut carry = mask + 1;
                for limb in &mut k {
                    (*limb, carry) = adc(*limb, carry, 0);
                }
            } else {
                *digit = low as i8;
            }
        }
        let mut high = 0;
        for limb in k.iter_mut().rev() {
            (*limb, high) = ((*limb >> 1) | (high << (BITS - 1)), *limb & 1);
        }
    }
    out
}

/// The integer that `bytes` hold, most significant byte first, or `None` if it
/// does not fit `N` limbs.
pub(crate) const fn from_bytes<const N: usize>(bytes: &[u8]) -> Option<Int<N>> {
    let mut out = [0; N];
    let mut i = 0;
    while i < bytes.len() {
        let byte = bytes[bytes.len() - 1 - i];
        let limb = i / (BITS / 8);
        if limb < N {
            out[limb] |= (byte as Limb) << (i % (BITS / 8) * 8);
        } else if byte != 0 {
            return None;
        }
        i += 1;
    }
    Some(out)
}

/// Reads hexadecimal digits, most significant first, as the standards print
/// their numbers. Spaces are passed over.
#[expect(
    clippy::panic,
    reason = "evaluated for constants alone, where a panic stops the build"
)]
pub(crate) const fn from_hex<const N: usize>(text: &str) -> Int<N> {
    let text = text.as_bytes();
    let mut out = [0; N];
    let mut digits = 0;
    let mut i = text.len();
    while i > 0 {
        i -= 1;
        let value = match text[i] {
            b'0'..=b'9' => text[i] - b'0',
            b'A'..=b'F' => text[i] - b'A' + 10,
            b' ' => continue,
            _ => panic!("a constant holds a byte that is no digit"),
        };
        assert!(digits / (BITS / 4) < N, "a constant fits its limbs");
        out[digits / (BITS / 4)] |= (value as Limb) << (digits % (BITS / 4) * 4);
        digits += 1;
    }
    out
}

impl<const N: usize> Modulus<N> {
    /// The constants of the odd modulus `m`.
    pub(crate) const fn new(m: Int<N>) -> Self {
        assert!(m[0] & 1 == 1, "the modulus is odd");
        // Newton's iteration doubles the correct low bits of the inverse of
        // `m[0]`, and an odd number is its own inverse in three bits.
        let mut inverse = m[0];
        let mut round = 0;
        while round < 6 {
            inverse = inverse.wrapping_mul((2 as Limb).wrapping_sub(m[0].wrapping_mul(inverse)));
            round += 1;
        }
        let mut new = Self {
            m,
            n0: inverse.wrapping_neg(),
            one: [0; N],
            r2: [0; N],
        };
        // One, doubled once for each bit of `R`, is `R`; doubled as often
        // again it is `R²`.
        let mut value = [0; N];
        value[0] = 1;
        let mut i = 0;
        while i < N * BITS {
            value = new.double(&value);
            i += 1;
        }
        new.one = value;
        while i < 2 * N * BITS {
            value = new.double(&value);
            i += 1;
        }
        new.r2 = value;
        new
    }

    /// `a` less the modulus where `carry` is set or `a` is not below it.
    const fn reduce_once(&self, a: &Int<N>, carry: Limb) -> Int<N> {
        if carry != 0 || !below(a, &self.m) {
            sub(a, &self.m).0
        } else {
            *a
        }
    }

    /// `a + b` for two values below the modulus.
    pub(crate) const fn add(&self, a: &Int<N>, b: &Int<N>) -> Int<N> {
        let (sum, carry) = add(a, b);
        self.reduce_once(&sum, carry)
    }

    /// `2a` for a value below the modulus.
    pub(crate) const fn double(&self, a: &Int<N>) -> Int<N> {
        self.add(a, a)
    }

    /// `a − b` for two values below the modulus.
    pub(crate) const fn sub(&self, a: &Int<N>, b: &Int<N>) -> Int<N> {
        let (difference, borrow) = sub(a, b);
        if borrow == 0 {
            difference
        } else {
            add(&difference, &self.m).0
        }
    }

    /// `a·b/R` for two values below the modulus: the product of two values in
    /// Montgomery form, in that form. Each round adds one limb of the product
    /// and divides by one limb, so the sum never needs twice the limbs.
    pub(crate) const fn mul(&self, a: &Int<N>, b: &Int<N>) -> Int<N> {
        let mut t = [0; N];
        let mut high: Limb = 0;
        let mut i = 0;
        while i < N {
            let mut carry = 0;
            let mut j = 0;
            while j < N {
                (t[j], carry) = mac(t[j], a[j], b[i], carry);
                j += 1;
            }
            let (top, over) = adc(high, carry, 0);
            let q = t[0].wrapping_mul(self.n0);
            // The lowest limb of `t + q·m` is zero and is dropped.
            let (_, mut carry) = mac(t[0], q, self.m[0], 0);
            let mut j = 1;
            while j < N {
                (t[j - 1], carry) = mac(t[j], q, self.m[j], carry);
                j += 1;
            }
            let (last, more) = adc(top, carry, 0);
            t[N - 1] = last;
            high = over + more;
            i += 1;
        }
        self.reduce_once(&t, high)
    }

    /// `a` in Montgomery form, for a value below the modulus.
    pub(crate) const fn enter(&self, a: &Int<N>) -> Int<N> {
        self.mul(a, &self.r2)
    }

    /// The value that `a` holds in Montgomery form.
    pub(crate) const fn leave(&self, a: &Int<N>) -> Int<N> {
        let mut one = [0; N];
        one[0] = 1;
        self.mul(a, &one)
    }

    /// `a` to the power `exponent`, in Montgomery form.
    const fn pow(&self, a: &Int<N>, exponent: &Int<N>) -> Int<N> {
        let mut out = self.one;
        let mut at = N * BITS;
        while at > 0 {
            at -= 1;
            out = self.mul(&out, &out);
            if bit(exponent, at) {
                out = self.mul(&out, a);
            }
        }
        out
    }

    /// `−a` for a value below the modulus.
    const fn negate(&self, a: &Int<N>) -> Int<N> {
        self.sub(&[0; N], a)
    }

    /// The inverse of a value that is not zero, in Montgomery form, for a
    /// prime modulus: the power of the modulus less two.
    const fn invert(&self, a: &Int<N>) -> Int<N> {
        let mut two = [0; N];
        two[0] = 2;
        self.pow(a, &sub(&self.m, &two).0)
    }
}

/// A curve `y² = x³ − 3x + b` over a prime field, with its base point.
pub(crate) struct Curve<const N: usize> {
    /// The prime of the field.
    pub(crate) field: Modulus<N>,
    /// The prime order of the base point.
    pub(crate) order: Modulus<N>,
    /// `b`, in Montgomery form.
    b: Int<N>,
    /// The multiples 1, 3, 5 and so on of the base point, in Montgomery form.
    base: [(Int<N>, Int<N>); BASE_POINTS],
    /// The bytes of one coordinate and of one integer of a signature.
    pub(crate) bytes: usize,
}

/// A point `(X/Z², Y/Z³)` in Montgomery form. A `z` of zero is the point at
/// infinity.
#[derive(Clone, Copy)]
struct Jacobian<const N: usize> {
    x: Int<N>,
    y: Int<N>,
    z: Int<N>,
}

/// A public key: a point of the curve, not the point at infinity, in
/// Montgomery form.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Point<const N: usize> {
    x: Int<N>,
    y: Int<N>,
}

impl<const N: usize> Curve<N> {
    /// The curve of the printed constants. The build stops where the base
    /// point is not on it.
    pub(crate) const fn new(p: &str, n: &str, b: &str, gx: &str, gy: &str, bytes: usize) -> Self {
        let field = Modulus::new(from_hex(p));
        let order = Modulus::new(from_hex(n));
        let b = field.enter(&from_hex(b));
        let g = (field.enter(&from_hex(gx)), field.enter(&from_hex(gy)));
        let mut curve = Self {
            field,
            order,
            b,
            base: [g; BASE_POINTS],
            bytes,
        };
        assert!(N * BITS < DIGITS, "a factor has a digit for each bit");
        assert!(curve.holds(&g.0, &g.1), "the base point is on the curve");
        curve.base = curve.odd_multiples(&g);
        curve
    }

    /// The multiples 1, 3, 5 and so on of `g`. One inversion divides by each
    /// `Z`: the inverse of a product, times all factors but one, is the
    /// inverse of that one. No multiple is the point at infinity.
    const fn odd_multiples(&self, g: &(Int<N>, Int<N>)) -> [(Int<N>, Int<N>); BASE_POINTS] {
        let f = &self.field;
        let first = Jacobian {
            x: g.0,
            y: g.1,
            z: f.one,
        };
        let twice = self.double(&first);
        let mut points = [first; BASE_POINTS];
        let mut before = [f.one; BASE_POINTS];
        let mut product = f.one;
        let mut i = 1;
        while i < BASE_POINTS {
            points[i] = self.add(&points[i - 1], &twice);
            before[i] = product;
            product = f.mul(&product, &points[i].z);
            i += 1;
        }
        let mut inverse = f.invert(&product);
        let mut out = [*g; BASE_POINTS];
        while i > 1 {
            i -= 1;
            let z = f.mul(&inverse, &before[i]);
            let zz = f.mul(&z, &z);
            out[i] = (
                f.mul(&points[i].x, &zz),
                f.mul(&f.mul(&points[i].y, &zz), &z),
            );
            inverse = f.mul(&inverse, &points[i].z);
        }
        out
    }

    /// Whether `y² = x³ − 3x + b`, for coordinates in Montgomery form.
    const fn holds(&self, x: &Int<N>, y: &Int<N>) -> bool {
        let f = &self.field;
        let cube = f.mul(&f.mul(x, x), x);
        let thrice = f.add(&f.double(x), x);
        let side = f.add(&f.sub(&cube, &thrice), &self.b);
        same(&f.mul(y, y), &side)
    }

    /// SEC 1, section 2.3.4, for the uncompressed form.
    pub(crate) fn point(&self, bytes: &[u8]) -> Result<Point<N>, KeyError> {
        let expected = 1 + 2 * self.bytes;
        let Some((prefix, rest)) = bytes.split_first().filter(|_| bytes.len() == expected) else {
            return Err(KeyError::InvalidLength {
                expected,
                actual: bytes.len(),
            });
        };
        if *prefix != 4 {
            return Err(KeyError::InvalidPrefix { prefix: *prefix });
        }
        let (x, y) = rest.split_at(self.bytes);
        let coordinate = |bytes: &[u8]| {
            from_bytes(bytes)
                .filter(|value| below(value, &self.field.m))
                .map(|value| self.field.enter(&value))
                .ok_or(KeyError::CoordinateOutOfRange)
        };
        let (x, y) = (coordinate(x)?, coordinate(y)?);
        if self.holds(&x, &y) {
            Ok(Point { x, y })
        } else {
            Err(KeyError::NotOnCurve)
        }
    }

    /// The double of a point.
    ///
    /// The tangent at `(x, y)` has the slope `(3x² − 3)/(2y)`. With `δ = Z²`
    /// that is `α/Z'`, where `α = 3(X − δ)(X + δ)` and `Z' = 2YZ`, the new
    /// `Z`. The double is `x' = slope² − 2x` and `y' = slope·(x − x') − y`.
    /// Multiplied by `Z'²` and `Z'³`, with `γ = Y²` and `β = Xγ`:
    ///
    /// - `X' = α² − 8β`, as `x·Z'² = 4XY² = 4β`;
    /// - `Y' = α(4β − X') − 8γ²`, as `y·Z'³ = 8Y⁴`;
    /// - `Z' = (Y + Z)² − γ − δ`, a square in place of the product.
    ///
    /// A point with `Z = 0` gives `Z' = 0`.
    const fn double(&self, p: &Jacobian<N>) -> Jacobian<N> {
        let f = &self.field;
        let delta = f.mul(&p.z, &p.z);
        let gamma = f.mul(&p.y, &p.y);
        let beta = f.mul(&p.x, &gamma);
        let product = f.mul(&f.sub(&p.x, &delta), &f.add(&p.x, &delta));
        let alpha = f.add(&f.double(&product), &product);
        let beta4 = f.double(&f.double(&beta));
        let x = f.sub(&f.mul(&alpha, &alpha), &f.double(&beta4));
        let sum = f.add(&p.y, &p.z);
        let z = f.sub(&f.sub(&f.mul(&sum, &sum), &gamma), &delta);
        let gamma2 = f.mul(&gamma, &gamma);
        let gamma8 = f.double(&f.double(&f.double(&gamma2)));
        let y = f.sub(&f.mul(&alpha, &f.sub(&beta4, &x)), &gamma8);
        Jacobian { x, y, z }
    }

    /// The sum of two points, whichever they are.
    ///
    /// Over the denominator `Z₁Z₂` the points are `x₁ = U₁/(Z₁Z₂)²` and
    /// `y₁ = S₁/(Z₁Z₂)³` with `U₁ = X₁Z₂²` and `S₁ = Y₁Z₂³`, and the same
    /// for the second with the indexes exchanged. Where `U₁ = U₂` the
    /// points have one `x`: they are equal and the sum is the double, or
    /// opposite and it is the point at infinity. Otherwise the chord has
    /// the slope `(y₂ − y₁)/(x₂ − x₁) = (S₂ − S₁)/(Z₁Z₂H)` with
    /// `H = U₂ − U₁`. That is `r/Z₃`, where `r = 2(S₂ − S₁)` and
    /// `Z₃ = 2Z₁Z₂H`, the new `Z`. The sum is `x₃ = slope² − x₁ − x₂` and
    /// `y₃ = slope·(x₁ − x₃) − y₁`. Multiplied by `Z₃²` and `Z₃³`, with
    /// `I = (2H)²`, `J = HI` and `V = U₁I`:
    ///
    /// - `X₃ = r² − J − 2V`, as `(U₁ + U₂)·I = 2V + J`;
    /// - `Y₃ = r(V − X₃) − 2S₁J`, as `y₁·Z₃³ = 8S₁H³ = 2S₁J`;
    /// - `Z₃ = ((Z₁ + Z₂)² − Z₁² − Z₂²)·H`, a square in place of the product.
    const fn add(&self, p: &Jacobian<N>, q: &Jacobian<N>) -> Jacobian<N> {
        let f = &self.field;
        if is_zero(&p.z) {
            return *q;
        }
        if is_zero(&q.z) {
            return *p;
        }
        let z1z1 = f.mul(&p.z, &p.z);
        let z2z2 = f.mul(&q.z, &q.z);
        let u1 = f.mul(&p.x, &z2z2);
        let u2 = f.mul(&q.x, &z1z1);
        let s1 = f.mul(&f.mul(&p.y, &q.z), &z2z2);
        let s2 = f.mul(&f.mul(&q.y, &p.z), &z1z1);
        if same(&u1, &u2) {
            return if same(&s1, &s2) {
                self.double(p)
            } else {
                self.infinity()
            };
        }
        let h = f.sub(&u2, &u1);
        let h2 = f.double(&h);
        let i = f.mul(&h2, &h2);
        let j = f.mul(&h, &i);
        let r = f.double(&f.sub(&s2, &s1));
        let v = f.mul(&u1, &i);
        let x = f.sub(&f.sub(&f.mul(&r, &r), &j), &f.double(&v));
        let y = f.sub(&f.mul(&r, &f.sub(&v, &x)), &f.double(&f.mul(&s1, &j)));
        let sum = f.add(&p.z, &q.z);
        let z = f.mul(&f.sub(&f.sub(&f.mul(&sum, &sum), &z1z1), &z2z2), &h);
        Jacobian { x, y, z }
    }

    /// The point at infinity.
    const fn infinity(&self) -> Jacobian<N> {
        Jacobian {
            x: self.field.one,
            y: self.field.one,
            z: [0; N],
        }
    }

    /// The sum of a point and the point `(x, y)`, whichever they are: the
    /// sum above where the second `Z` is one, which saves five
    /// multiplications. Then `U₁ = X₁`, `S₁ = Y₁` and `Z₃ = 2Z₁H`.
    fn add_affine(&self, p: &Jacobian<N>, x: &Int<N>, y: &Int<N>) -> Jacobian<N> {
        let f = &self.field;
        if is_zero(&p.z) {
            return Jacobian {
                x: *x,
                y: *y,
                z: f.one,
            };
        }
        let z1z1 = f.mul(&p.z, &p.z);
        let u2 = f.mul(x, &z1z1);
        let s2 = f.mul(&f.mul(y, &p.z), &z1z1);
        if u2 == p.x {
            return if s2 == p.y {
                self.double(p)
            } else {
                self.infinity()
            };
        }
        let h = f.sub(&u2, &p.x);
        let h2 = f.double(&h);
        let i = f.mul(&h2, &h2);
        let j = f.mul(&h, &i);
        let r = f.double(&f.sub(&s2, &p.y));
        let v = f.mul(&p.x, &i);
        let x = f.sub(&f.sub(&f.mul(&r, &r), &j), &f.double(&v));
        let y = f.sub(&f.mul(&r, &f.sub(&v, &x)), &f.double(&f.mul(&p.y, &j)));
        let z = f.double(&f.mul(&p.z, &h));
        Jacobian { x, y, z }
    }

    /// `u1·G + u2·Q` for two factors that are at most the order. Each factor
    /// is written in digits that are odd or zero, with zeros between them, and
    /// the two share their doublings. A digit adds an odd multiple of its
    /// point or takes one away.
    fn mul_double(&self, u1: &Int<N>, u2: &Int<N>, q: &Point<N>) -> Jacobian<N> {
        let f = &self.field;
        let first = Jacobian {
            x: q.x,
            y: q.y,
            z: f.one,
        };
        let twice = self.double(&first);
        let mut odd = [first; KEY_POINTS];
        let mut last = first;
        for point in odd.iter_mut().skip(1) {
            last = self.add(&last, &twice);
            *point = last;
        }
        let of_base = digits(u1, BASE_WIDTH);
        let of_key = digits(u2, KEY_WIDTH);
        let pairs = of_base.iter().zip(&of_key).rev();
        let mut out = self.infinity();
        for (&g, &k) in pairs.skip_while(|&(&g, &k)| g == 0 && k == 0) {
            out = self.double(&out);
            if g != 0
                && let Some((x, y)) = self.base.get(usize::from(g.unsigned_abs() / 2))
            {
                let y = if g < 0 { f.negate(y) } else { *y };
                out = self.add_affine(&out, x, &y);
            }
            if k != 0
                && let Some(point) = odd.get(usize::from(k.unsigned_abs() / 2))
            {
                let mut point = *point;
                if k < 0 {
                    point.y = f.negate(&point.y);
                }
                out = self.add(&out, &point);
            }
        }
        out
    }

    /// The two integers of a signature, each of the bytes of the curve, in the
    /// range that FIPS 186-5 requires.
    fn parts(&self, signature: &[u8]) -> Result<(Int<N>, Int<N>), VerifyError> {
        let (r, s) = signature.split_at(signature.len() / 2);
        let part = |bytes: &[u8]| {
            from_bytes(bytes).filter(|value| !is_zero(value) && below(value, &self.order.m))
        };
        Ok((
            part(r).ok_or(VerifyError::ROutOfRange)?,
            part(s).ok_or(VerifyError::SOutOfRange)?,
        ))
    }

    /// FIPS 186-5, section 6.4.2, for a digest that has no more bits than the
    /// order and a signature of twice the bytes of the curve.
    pub(crate) fn verify(
        &self,
        q: &Point<N>,
        digest: &[u8],
        signature: &[u8],
    ) -> Result<(), VerifyError> {
        let n = &self.order;
        let (r, s) = self.parts(signature)?;
        // A digest of as many bits as the order is below twice the order.
        let e = from_bytes(digest).ok_or(VerifyError::Mismatch)?;
        let e = n.enter(&n.reduce_once(&e, 0));
        let w = n.invert(&n.enter(&s));
        let u1 = n.leave(&n.mul(&e, &w));
        let u2 = n.leave(&n.mul(&n.enter(&r), &w));
        let point = self.mul_double(&u1, &u2, q);
        if is_zero(&point.z) {
            return Err(VerifyError::Mismatch);
        }
        // `x = X/Z²` is `r` modulo the order if it is `r` or `r` more the
        // order, without an inversion.
        let f = &self.field;
        let zz = f.mul(&point.z, &point.z);
        let is = |x: &Int<N>| point.x == f.mul(&f.enter(x), &zz);
        let (next, carry) = add(&r, &n.m);
        if is(&r) || (carry == 0 && below(&next, &f.m) && is(&next)) {
            Ok(())
        } else {
            Err(VerifyError::Mismatch)
        }
    }

    /// The coordinates of a point, most significant byte first, each in the
    /// bytes of the curve at the end of its half of `out`.
    pub(crate) fn coordinates(&self, point: &Point<N>, out: &mut [u8]) {
        let (x, y) = out.split_at_mut(out.len() / 2);
        to_bytes(&self.field.leave(&point.x), x);
        to_bytes(&self.field.leave(&point.y), y);
    }
}

/// Writes the low bytes of `value` to `out`, most significant byte first.
#[expect(
    clippy::cast_possible_truncation,
    reason = "each byte is a cut of a limb"
)]
fn to_bytes<const N: usize>(value: &Int<N>, out: &mut [u8]) {
    for (i, byte) in out.iter_mut().rev().enumerate() {
        *byte = value
            .get(i / (BITS / 8))
            .map_or(0, |limb| (limb >> (i % (BITS / 8) * 8)) as u8);
    }
}

/// Reads a DER length and returns it with what follows. `None` is a form that
/// DER does not allow, or a length above what the target can address.
fn der_length(input: &[u8]) -> Option<(usize, &[u8])> {
    let (&first, rest) = input.split_first()?;
    if first < 0x80 {
        return Some((usize::from(first), rest));
    }
    // The long form: a count of bytes, then the length in the fewest bytes
    // that hold it. A count of zero is the indefinite form.
    let count = usize::from(first & 0x7F);
    let (bytes, rest) = rest.split_at_checked(count)?;
    let &lead = bytes.first()?;
    if lead == 0 || count > size_of::<usize>() || (count == 1 && lead < 0x80) {
        return None;
    }
    let length = bytes
        .iter()
        .fold(0, |length: usize, &byte| (length << 8) | usize::from(byte));
    Some((length, rest))
}

/// Reads one DER INTEGER that is not negative into `out`, most significant
/// byte first at the end, and returns what follows it. `None` is a form that
/// DER does not allow; `Some(Err(()))` is a value that does not fit.
fn der_integer<'a>(input: &'a [u8], out: &mut [u8]) -> Option<(Result<(), ()>, &'a [u8])> {
    let (&tag, rest) = input.split_first()?;
    if tag != 0x02 {
        return None;
    }
    let (length, rest) = der_length(rest)?;
    let (value, rest) = rest.split_at_checked(length)?;
    let (&first, tail) = value.split_first()?;
    if first >= 0x80 {
        return None;
    }
    let digits = if first == 0 {
        // A leading zero stands only before a byte with its top bit set.
        if tail.first().is_some_and(|&next| next < 0x80) {
            return None;
        }
        tail
    } else {
        value
    };
    let Some(start) = out.len().checked_sub(digits.len()) else {
        return Some((Err(()), rest));
    };
    out.fill(0);
    if let Some(low) = out.get_mut(start..) {
        low.copy_from_slice(digits);
    }
    Some((Ok(()), rest))
}

/// Reads `SEQUENCE { r INTEGER, s INTEGER }` in DER into `out`, whose halves
/// take `r` and `s`. An integer that does not fit its half is out of range.
pub(crate) fn der_signature(input: &[u8], out: &mut [u8]) -> Result<(), VerifyError> {
    let malformed = VerifyError::InvalidEncoding;
    let (&tag, rest) = input.split_first().ok_or(malformed)?;
    if tag != 0x30 {
        return Err(malformed);
    }
    let (length, body) = der_length(rest).ok_or(malformed)?;
    if body.len() != length {
        return Err(malformed);
    }
    let half = out.len() / 2;
    let (r, s) = out.split_at_mut(half);
    let (r_fits, rest) = der_integer(body, r).ok_or(malformed)?;
    let (s_fits, rest) = der_integer(rest, s).ok_or(malformed)?;
    if !rest.is_empty() {
        return Err(malformed);
    }
    r_fits.map_err(|()| VerifyError::ROutOfRange)?;
    s_fits.map_err(|()| VerifyError::SOutOfRange)
}

#[cfg(test)]
mod tests {
    use super::{Curve, Point, is_zero, sub};
    use crate::{p384, p521};

    /// The order times the base point is the point at infinity, however the
    /// two factors share it, and the sum of the base point and itself is a
    /// point of the curve.
    fn check<const N: usize>(curve: &Curve<N>) {
        let f = &curve.field;
        let (x, y) = curve.base[0];
        let g = Point { x, y };
        let zero = [0; N];
        let mut one = zero;
        one[0] = 1;
        let n = curve.order.m;
        let less = sub(&n, &one).0;
        assert!(is_zero(&curve.mul_double(&n, &zero, &g).z));
        assert!(is_zero(&curve.mul_double(&zero, &n, &g).z));
        assert!(is_zero(&curve.mul_double(&less, &one, &g).z));
        assert!(!is_zero(&curve.mul_double(&less, &zero, &g).z));

        let twice = curve.mul_double(&one, &one, &g);
        let inverse = f.invert(&twice.z);
        assert_eq!(f.mul(&twice.z, &inverse), f.one);
        let square = f.mul(&inverse, &inverse);
        let x = f.mul(&twice.x, &square);
        let y = f.mul(&twice.y, &f.mul(&square, &inverse));
        assert!(curve.holds(&x, &y));
        assert_ne!(x, g.x);
        assert_eq!(f.leave(&f.enter(&less)), less);
    }

    #[test]
    fn the_order_times_the_base_point_is_the_point_at_infinity() {
        check(&p384::CURVE);
        check(&p521::CURVE);
    }
}
