// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! An exact rational oracle for numeric conversions: the value a conversion should
//! produce, computed from the source's exact value with integer arithmetic only.
//!
//! A test of a float conversion against a float is a test of one rounding against
//! another, so this module never forms a float from anything but the exact rounding it
//! computes. A [`Rational`] holds `±numerator / denominator` over [`Natural`], an
//! unbounded unsigned integer. It is built from an integer, a decimal mantissa and
//! scale, a decimal numeral, or the exact binary value of an `f64`/`f32`, and rounded:
//!
//! * [`Rational::to_f64`] / [`Rational::to_f32`]: to nearest, ties to even, at the
//!   format's precision, subnormals included, overflowing to an infinity and keeping
//!   the sign of a zero (IEEE 754 `roundTiesToEven`, XSD 1.1 `floatingPointRound`);
//! * [`Rational::round_to_scale_ties_toward_zero`]: to the nearest multiple of
//!   `10^-scale`, ties toward zero (`XPath` F&O 3.1 §19.1.2.3's float-to-decimal cast);
//! * [`Rational::round_to_scale`]: to a multiple of `10^-scale` in any of the
//!   nine [`Direction`]s, with [`Rational::add`], [`Rational::sub`],
//!   [`Rational::mul`], [`Rational::div`], [`Rational::cmp_value`] and
//!   [`Rational::to_canonical_decimal`] for checking arithmetic and canonical forms;
//! * [`Rational::truncate_toward_zero`]: to the integer obtained by discarding the
//!   fractional part, or `None` outside `i128` (`XPath` F&O 3.1 §19.1.2.4's cast to
//!   `xs:integer`).
//!
//! The arithmetic is schoolbook and slow by design: it has to be obviously right, not
//! fast, and it shares no code with any implementation it checks.

#![expect(
    clippy::cast_possible_truncation,
    clippy::string_slice,
    reason = "a limb is the low half of a word, and a numeral is ASCII"
)]

use std::cmp::Ordering;

/// An unbounded unsigned integer: little-endian base-2^32 limbs, no trailing zero
/// limb (zero is the empty vector).
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Natural {
    limbs: Vec<u32>,
}

impl Natural {
    /// The natural number `value`.
    #[must_use]
    pub fn from_u128(mut value: u128) -> Self {
        let mut limbs = Vec::new();
        while value != 0 {
            limbs.push((value & 0xFFFF_FFFF) as u32);
            value >>= 32;
        }
        Self { limbs }
    }

    /// Whether this is zero.
    #[must_use]
    pub fn is_zero(&self) -> bool {
        self.limbs.is_empty()
    }

    /// The number of significant bits (zero has none).
    #[must_use]
    pub fn bit_len(&self) -> u64 {
        self.limbs.last().map_or(0, |top| {
            (self.limbs.len() as u64 - 1) * 32 + u64::from(32 - top.leading_zeros())
        })
    }

    /// Whether the lowest bit is set.
    #[must_use]
    pub fn is_odd(&self) -> bool {
        self.limbs.first().is_some_and(|low| low & 1 == 1)
    }

    fn trim(mut self) -> Self {
        self.trim_mut();
        self
    }
    fn trim_mut(&mut self) {
        while self.limbs.last() == Some(&0) {
            self.limbs.pop();
        }
    }

    /// `self × factor`.
    #[must_use]
    pub fn mul_small(&self, factor: u32) -> Self {
        let mut product = self.clone();
        product.mul_add_small(factor, 0);
        product
    }

    fn mul_add_small(&mut self, factor: u32, add: u32) {
        let mut carry = u64::from(add);
        for limb in &mut self.limbs {
            let product = u64::from(*limb) * u64::from(factor) + carry;
            *limb = product as u32;
            carry = product >> 32;
        }
        if carry != 0 {
            self.limbs.push(carry as u32);
        }
        self.trim_mut();
    }

    /// `self × 2^shift`.
    ///
    /// # Panics
    ///
    /// When the result does not fit in memory.
    #[must_use]
    pub fn shl(&self, shift: u64) -> Self {
        if self.is_zero() {
            return Self::default();
        }
        let whole = usize::try_from(shift / 32).expect("a shift that fits memory");
        let bits = (shift % 32) as u32;
        let mut limbs = vec![0_u32; whole];
        let mut carry = 0_u32;
        for &limb in &self.limbs {
            if bits == 0 {
                limbs.push(limb);
            } else {
                limbs.push((limb << bits) | carry);
                carry = limb >> (32 - bits);
            }
        }
        limbs.push(carry);
        Self { limbs }.trim()
    }

    /// `self × 10^exponent`.
    #[must_use]
    pub fn mul_pow10(&self, exponent: u32) -> Self {
        let mut product = self.clone();
        for _ in 0..exponent / 9 {
            product.mul_add_small(1_000_000_000, 0);
        }
        product.mul_add_small(10_u32.pow(exponent % 9), 0);
        product
    }

    /// `self + other`.
    #[must_use]
    pub fn add(&self, other: &Self) -> Self {
        let mut limbs = Vec::with_capacity(self.limbs.len().max(other.limbs.len()) + 1);
        let mut carry = 0_u64;
        for index in 0..self.limbs.len().max(other.limbs.len()) {
            let sum = u64::from(self.limbs.get(index).copied().unwrap_or(0))
                + u64::from(other.limbs.get(index).copied().unwrap_or(0))
                + carry;
            limbs.push((sum & 0xFFFF_FFFF) as u32);
            carry = sum >> 32;
        }
        limbs.push(carry as u32);
        Self { limbs }.trim()
    }

    /// `self - other`, which must not be negative.
    ///
    /// # Panics
    ///
    /// When `other > self`.
    #[must_use]
    pub fn sub(&self, other: &Self) -> Self {
        assert!(*self >= *other, "a natural difference is not negative");
        let mut result = self.clone();
        result.sub_assign(other);
        result
    }

    fn sub_assign(&mut self, other: &Self) {
        let mut borrow = false;
        for (index, limb) in self.limbs.iter_mut().enumerate() {
            (*limb, borrow) =
                limb.borrowing_sub(other.limbs.get(index).copied().unwrap_or(0), borrow);
        }
        debug_assert!(!borrow);
        self.trim_mut();
    }

    /// `self × other`.
    #[must_use]
    pub fn mul(&self, other: &Self) -> Self {
        let mut limbs = vec![0_u32; self.limbs.len() + other.limbs.len() + 1];
        for (i, &a) in self.limbs.iter().enumerate() {
            let mut carry = 0_u64;
            for (j, &b) in other.limbs.iter().enumerate() {
                let cell = u64::from(limbs[i + j]) + u64::from(a) * u64::from(b) + carry;
                limbs[i + j] = (cell & 0xFFFF_FFFF) as u32;
                carry = cell >> 32;
            }
            let mut at = i + other.limbs.len();
            while carry != 0 {
                let cell = u64::from(limbs[at]) + carry;
                limbs[at] = (cell & 0xFFFF_FFFF) as u32;
                carry = cell >> 32;
                at += 1;
            }
        }
        Self { limbs }.trim()
    }

    /// `(⌊self / divisor⌋, self mod divisor)` by binary long division.
    ///
    /// # Panics
    ///
    /// When `divisor` is zero.
    #[must_use]
    pub fn div_rem(&self, divisor: &Self) -> (Self, Self) {
        assert!(!divisor.is_zero(), "division by zero");
        if let [single] = divisor.limbs.as_slice() {
            let (quotient, remainder) = self.div_small(*single);
            return (quotient, Self::from_u128(u128::from(remainder)));
        }
        let mut quotient = Self {
            limbs: vec![0; self.limbs.len()],
        };
        let mut remainder = Self {
            limbs: Vec::with_capacity(self.limbs.len().min(divisor.limbs.len() + 1)),
        };
        for (i, limb) in self.limbs.iter().enumerate().rev() {
            for bit in (0..32).rev() {
                remainder.mul_add_small(2, (limb >> bit) & 1);
                if remainder >= *divisor {
                    remainder.sub_assign(divisor);
                    quotient.limbs[i] |= 1 << bit;
                }
            }
        }
        (quotient.trim(), remainder)
    }

    /// The value, when it fits a `u128`.
    #[must_use]
    pub fn to_u128(&self) -> Option<u128> {
        if self.limbs.len() > 4 {
            return None;
        }
        Some(
            self.limbs
                .iter()
                .rev()
                .fold(0_u128, |value, &limb| (value << 32) | u128::from(limb)),
        )
    }
}

impl Ord for Natural {
    fn cmp(&self, other: &Self) -> Ordering {
        self.limbs
            .len()
            .cmp(&other.limbs.len())
            .then_with(|| self.limbs.iter().rev().cmp(other.limbs.iter().rev()))
    }
}

impl PartialOrd for Natural {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// An exact rational `±numerator / denominator` (denominator never zero). Zero keeps
/// the sign it was built with, so a negative zero rounds to `-0.0`.
#[derive(Clone, Debug)]
pub struct Rational {
    negative: bool,
    numerator: Natural,
    denominator: Natural,
}

/// The parameters of an IEEE 754 binary format that rounding needs.
struct Binary {
    /// Significand precision in bits, the hidden bit included (53, 24).
    precision: u32,
    /// The smallest normal exponent (-1022, -126).
    min_exponent: i64,
    /// The largest finite exponent (1023, 127).
    max_exponent: i64,
}

const BINARY64: Binary = Binary {
    precision: 53,
    min_exponent: -1022,
    max_exponent: 1023,
};

const BINARY32: Binary = Binary {
    precision: 24,
    min_exponent: -126,
    max_exponent: 127,
};

/// A rounded binary value: `±significand × 2^exponent`, or an infinity.
enum Rounded {
    Finite {
        negative: bool,
        significand: u64,
        exponent: i64,
    },
    Infinite {
        negative: bool,
    },
}

impl Rational {
    /// `±numerator / denominator`.
    ///
    /// # Panics
    ///
    /// When `denominator` is zero.
    #[must_use]
    pub fn new(negative: bool, numerator: Natural, denominator: Natural) -> Self {
        assert!(
            !denominator.is_zero(),
            "a rational has a nonzero denominator"
        );
        Self {
            negative,
            numerator,
            denominator,
        }
    }

    /// The integer `value`.
    #[must_use]
    pub fn from_i128(value: i128) -> Self {
        Self::new(
            value < 0,
            Natural::from_u128(value.unsigned_abs()),
            Natural::from_u128(1),
        )
    }

    /// The decimal `mantissa × 10^-scale`.
    #[must_use]
    pub fn from_decimal(mantissa: i128, scale: u32) -> Self {
        Self::new(
            mantissa < 0,
            Natural::from_u128(mantissa.unsigned_abs()),
            Natural::from_u128(1).mul_pow10(scale),
        )
    }

    /// The exact value of a decimal numeral: an optional sign, digits with at most one
    /// point, and an optional `e`/`E` exponent. `None` for anything else (including
    /// the special values, which are not rationals).
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let (negative, body) = match text.as_bytes().first()? {
            b'-' => (true, &text[1..]),
            b'+' => (false, &text[1..]),
            _ => (false, text),
        };
        let (number, exponent) = match body.find(['e', 'E']) {
            Some(at) => (&body[..at], body[at + 1..].parse::<i64>().ok()?),
            None => (body, 0),
        };
        let (whole, fraction) = number.split_once('.').unwrap_or((number, ""));
        if whole.is_empty() && fraction.is_empty() {
            return None;
        }
        let mut digits = Natural::default();
        let mut group = 0;
        let mut width = 0;
        for byte in whole.bytes().chain(fraction.bytes()) {
            if !byte.is_ascii_digit() {
                return None;
            }
            group = group * 10 + u32::from(byte - b'0');
            width += 1;
            if width == 9 {
                digits.mul_add_small(1_000_000_000, group);
                group = 0;
                width = 0;
            }
        }
        if width != 0 {
            digits.mul_add_small(10_u32.pow(width), group);
        }
        let shift = exponent.checked_sub(i64::try_from(fraction.len()).ok()?)?;
        let power = u32::try_from(shift.unsigned_abs()).ok()?;
        Some(if shift >= 0 {
            Self::new(negative, digits.mul_pow10(power), Natural::from_u128(1))
        } else {
            Self::new(negative, digits, Natural::from_u128(1).mul_pow10(power))
        })
    }

    /// The exact value of a finite `f64`.
    ///
    /// # Panics
    ///
    /// When `value` is `NaN` or infinite.
    #[must_use]
    pub fn from_f64(value: f64) -> Self {
        assert!(value.is_finite(), "a finite double");
        let bits = value.to_bits();
        let biased = i64::try_from((bits >> 52) & 0x7FF).expect("an exponent");
        let fraction = bits & ((1 << 52) - 1);
        let (significand, exponent) = if biased == 0 {
            (fraction, -1074)
        } else {
            (fraction | (1 << 52), biased - 1075)
        };
        Self::binary(bits >> 63 == 1, significand, exponent)
    }

    /// The exact value of a finite `f32`.
    ///
    /// # Panics
    ///
    /// When `value` is `NaN` or infinite.
    #[must_use]
    pub fn from_f32(value: f32) -> Self {
        assert!(value.is_finite(), "a finite float");
        let bits = value.to_bits();
        let biased = i64::from((bits >> 23) & 0xFF);
        let fraction = u64::from(bits & ((1 << 23) - 1));
        let (significand, exponent) = if biased == 0 {
            (fraction, -149)
        } else {
            (fraction | (1 << 23), biased - 150)
        };
        Self::binary(bits >> 31 == 1, significand, exponent)
    }

    fn binary(negative: bool, significand: u64, exponent: i64) -> Self {
        let significand = Natural::from_u128(u128::from(significand));
        if exponent >= 0 {
            Self::new(
                negative,
                significand.shl(exponent.unsigned_abs()),
                Natural::from_u128(1),
            )
        } else {
            Self::new(
                negative,
                significand,
                Natural::from_u128(1).shl(exponent.unsigned_abs()),
            )
        }
    }

    /// Whether this is negative (a negative zero included).
    #[must_use]
    pub const fn is_negative(&self) -> bool {
        self.negative
    }

    /// Whether the two values are equal (the signs of zeros aside).
    #[must_use]
    pub fn value_eq(&self, other: &Self) -> bool {
        if self.numerator.is_zero() && other.numerator.is_zero() {
            return true;
        }
        // a/b = c/d exactly when a·d = c·b.
        let left = self.numerator.mul(&other.denominator);
        let right = other.numerator.mul(&self.denominator);
        self.negative == other.negative && left == right
    }

    /// The magnitude compared with `2^exponent`.
    fn cmp_pow2(&self, exponent: i64) -> Ordering {
        if exponent >= 0 {
            self.numerator
                .cmp(&self.denominator.shl(exponent.unsigned_abs()))
        } else {
            self.numerator
                .shl(exponent.unsigned_abs())
                .cmp(&self.denominator)
        }
    }

    /// The magnitude compared with `limit`.
    #[must_use]
    pub fn cmp_magnitude(&self, limit: &Self) -> Ordering {
        self.numerator
            .mul(&limit.denominator)
            .cmp(&limit.numerator.mul(&self.denominator))
    }

    /// Round to `format` to nearest, ties to even.
    fn round_binary(&self, format: &Binary) -> Rounded {
        let negative = self.negative;
        if self.numerator.is_zero() {
            return Rounded::Finite {
                negative,
                significand: 0,
                exponent: 0,
            };
        }
        // The binade: 2^e ≤ |x| < 2^(e+1), found from the bit lengths and fixed up.
        let mut binade = i64::try_from(self.numerator.bit_len()).expect("bits")
            - i64::try_from(self.denominator.bit_len()).expect("bits");
        while self.cmp_pow2(binade) == Ordering::Less {
            binade -= 1;
        }
        while self.cmp_pow2(binade + 1) != Ordering::Less {
            binade += 1;
        }
        // The quantum 2^q of the target grid at this binade (fixed below the normal
        // range: the subnormal grid).
        let quantum = binade.max(format.min_exponent) - i64::from(format.precision) + 1;
        // significand = |x| / 2^q = A / B, rounded to an integer.
        let (scaled, divisor) = if quantum >= 0 {
            (
                self.numerator.clone(),
                self.denominator.shl(quantum.unsigned_abs()),
            )
        } else {
            (
                self.numerator.shl(quantum.unsigned_abs()),
                self.denominator.clone(),
            )
        };
        let (floor, remainder) = scaled.div_rem(&divisor);
        let twice = remainder.shl(1);
        let up = match twice.cmp(&divisor) {
            Ordering::Greater => true,
            Ordering::Equal => floor.is_odd(),
            Ordering::Less => false,
        };
        let mut significand = floor
            .add(&Natural::from_u128(u128::from(up)))
            .to_u128()
            .and_then(|value| u64::try_from(value).ok())
            .expect("a significand of at most precision + 1 bits");
        let mut exponent = quantum;
        if significand == 1 << format.precision {
            significand >>= 1;
            exponent += 1;
        }
        if exponent + i64::from(format.precision) - 1 > format.max_exponent {
            return Rounded::Infinite { negative };
        }
        Rounded::Finite {
            negative,
            significand,
            exponent,
        }
    }

    /// The `f64` nearest this value, ties to even.
    ///
    /// # Panics
    ///
    /// Only on a defect of this module: each checked step has a proven bound.
    #[must_use]
    pub fn to_f64(&self) -> f64 {
        match self.round_binary(&BINARY64) {
            Rounded::Infinite { negative } => {
                if negative {
                    f64::NEG_INFINITY
                } else {
                    f64::INFINITY
                }
            }
            Rounded::Finite {
                negative,
                significand,
                exponent,
            } => {
                let sign = u64::from(negative) << 63;
                if significand == 0 {
                    return f64::from_bits(sign);
                }
                let bits = if significand < 1 << 52 {
                    // Subnormal: exponent is the subnormal quantum, -1074.
                    significand
                } else {
                    let biased = u64::try_from(exponent + 52 + 1023).expect("a normal exponent");
                    (biased << 52) | (significand & ((1 << 52) - 1))
                };
                f64::from_bits(sign | bits)
            }
        }
    }

    /// The `f32` nearest this value, ties to even — rounded once, never via `f64`.
    ///
    /// # Panics
    ///
    /// Only on a defect of this module: each checked step has a proven bound.
    #[must_use]
    pub fn to_f32(&self) -> f32 {
        match self.round_binary(&BINARY32) {
            Rounded::Infinite { negative } => {
                if negative {
                    f32::NEG_INFINITY
                } else {
                    f32::INFINITY
                }
            }
            Rounded::Finite {
                negative,
                significand,
                exponent,
            } => {
                let sign = u32::from(negative) << 31;
                let significand = u32::try_from(significand).expect("24 bits");
                if significand == 0 {
                    return f32::from_bits(sign);
                }
                let bits = if significand < 1 << 23 {
                    significand
                } else {
                    let biased = u32::try_from(exponent + 23 + 127).expect("a normal exponent");
                    (biased << 23) | (significand & ((1 << 23) - 1))
                };
                f32::from_bits(sign | bits)
            }
        }
    }

    /// The value with its fractional part discarded (rounded toward zero), as an
    /// `i128`, or `None` when that integer does not fit one.
    #[must_use]
    pub fn truncate_toward_zero(&self) -> Option<i128> {
        let (whole, _) = self.numerator.div_rem(&self.denominator);
        let magnitude = whole.to_u128()?;
        if self.negative {
            0_i128.checked_sub_unsigned(magnitude)
        } else {
            i128::try_from(magnitude).ok()
        }
    }

    /// The nearest multiple of `10^-scale`, ties toward zero, keeping this value's
    /// sign.
    #[must_use]
    pub fn round_to_scale_ties_toward_zero(&self, scale: u32) -> Self {
        let unit = Natural::from_u128(1).mul_pow10(scale);
        let (floor, remainder) = self.numerator.mul_pow10(scale).div_rem(&self.denominator);
        let up = remainder.shl(1) > self.denominator;
        let count = floor.add(&Natural::from_u128(u128::from(up)));
        Self::new(self.negative, count, unit)
    }
}

/// A direction for rounding to a decimal grid, as the oracle decides it: the
/// lower neighbour (the magnitude truncated), the upper one, or — between them —
/// the nearer, with the named rule for an exact tie.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// The lower-magnitude neighbour.
    TowardZero,
    /// The upper-magnitude neighbour of an inexact value.
    AwayFromZero,
    /// The neighbour toward negative infinity.
    Floor,
    /// The neighbour toward positive infinity.
    Ceiling,
    /// The nearer neighbour; a tie takes the even one.
    HalfEven,
    /// The nearer neighbour; a tie takes the upper magnitude.
    HalfAwayFromZero,
    /// The nearer neighbour; a tie takes the lower magnitude.
    HalfTowardZero,
    /// The nearer neighbour; a tie takes the one toward positive infinity.
    HalfCeiling,
    /// The nearer neighbour; a tie takes the one toward negative infinity.
    HalfFloor,
}

impl Natural {
    /// `(⌊self / divisor⌋, self mod divisor)` for a small nonzero divisor.
    fn div_small(&self, divisor: u32) -> (Self, u32) {
        let mut limbs = vec![0_u32; self.limbs.len()];
        let mut remainder = 0_u64;
        for (index, &limb) in self.limbs.iter().enumerate().rev() {
            let current = (remainder << 32) | u64::from(limb);
            limbs[index] = u32::try_from(current / u64::from(divisor)).expect("a limb");
            remainder = current % u64::from(divisor);
        }
        (
            Self { limbs }.trim(),
            u32::try_from(remainder).expect("below the divisor"),
        )
    }

    /// The number of trailing zero bits (zero for zero).
    fn trailing_zeros(&self) -> u64 {
        let mut zeros = 0_u64;
        for &limb in &self.limbs {
            if limb == 0 {
                zeros += 32;
            } else {
                return zeros + u64::from(limb.trailing_zeros());
            }
        }
        0
    }

    /// `⌊self / 2^shift⌋`.
    fn shr(&self, shift: u64) -> Self {
        let whole = usize::try_from(shift / 32).expect("a shift that fits memory");
        if whole >= self.limbs.len() {
            return Self::default();
        }
        let bits = (shift % 32) as u32;
        let rest = &self.limbs[whole..];
        let limbs = (0..rest.len())
            .map(|index| {
                if bits == 0 {
                    rest[index]
                } else {
                    let high = rest.get(index + 1).map_or(0, |next| next << (32 - bits));
                    (rest[index] >> bits) | high
                }
            })
            .collect();
        Self { limbs }.trim()
    }

    /// The greatest common divisor, by the binary algorithm (`gcd(0, n) = n`).
    #[must_use]
    pub fn gcd(&self, other: &Self) -> Self {
        if self.is_zero() {
            return other.clone();
        }
        if other.is_zero() {
            return self.clone();
        }
        let shift = self.trailing_zeros().min(other.trailing_zeros());
        let mut a = self.shr(self.trailing_zeros());
        let mut b = other.clone();
        loop {
            b = b.shr(b.trailing_zeros());
            if a > b {
                std::mem::swap(&mut a, &mut b);
            }
            b = b.sub(&a);
            if b.is_zero() {
                return a.shl(shift);
            }
        }
    }

    /// The decimal digits of the value (`"0"` for zero).
    ///
    /// # Panics
    ///
    /// Only on a defect of this module: each checked step has a proven bound.
    #[must_use]
    pub fn to_decimal_string(&self) -> String {
        if self.is_zero() {
            return "0".to_owned();
        }
        let mut digits = Vec::new();
        let mut value = self.clone();
        while !value.is_zero() {
            let (quotient, digit) = value.div_small(10);
            digits.push(char::from(b'0' + u8::try_from(digit).expect("a digit")));
            value = quotient;
        }
        digits.iter().rev().collect()
    }
}

impl Rational {
    /// Whether this is zero (of either sign).
    #[must_use]
    pub fn is_zero(&self) -> bool {
        self.numerator.is_zero()
    }

    /// The value negated.
    #[must_use]
    pub fn neg(&self) -> Self {
        Self::new(
            !self.negative,
            self.numerator.clone(),
            self.denominator.clone(),
        )
    }

    /// `self + other`, exactly.
    #[must_use]
    pub fn add(&self, other: &Self) -> Self {
        let left = self.numerator.mul(&other.denominator);
        let right = other.numerator.mul(&self.denominator);
        let denominator = self.denominator.mul(&other.denominator);
        if self.negative == other.negative {
            return Self::new(self.negative, left.add(&right), denominator);
        }
        if left >= right {
            Self::new(self.negative, left.sub(&right), denominator)
        } else {
            Self::new(other.negative, right.sub(&left), denominator)
        }
    }

    /// `self − other`, exactly.
    #[must_use]
    pub fn sub(&self, other: &Self) -> Self {
        self.add(&other.neg())
    }

    /// `self × other`, exactly.
    #[must_use]
    pub fn mul(&self, other: &Self) -> Self {
        Self::new(
            self.negative != other.negative,
            self.numerator.mul(&other.numerator),
            self.denominator.mul(&other.denominator),
        )
    }

    /// `self ÷ other`, exactly; `None` for a zero divisor.
    #[must_use]
    pub fn div(&self, other: &Self) -> Option<Self> {
        if other.numerator.is_zero() {
            return None;
        }
        Some(Self::new(
            self.negative != other.negative,
            self.numerator.mul(&other.denominator),
            self.denominator.mul(&other.numerator),
        ))
    }

    /// The signed order of the two values (zeros of either sign are equal).
    #[must_use]
    pub fn cmp_value(&self, other: &Self) -> Ordering {
        let sign = |value: &Self| {
            if value.numerator.is_zero() {
                0
            } else if value.negative {
                -1
            } else {
                1
            }
        };
        let (left, right) = (sign(self), sign(other));
        if left != right {
            return left.cmp(&right);
        }
        let magnitude = self.cmp_magnitude(other);
        if left < 0 {
            magnitude.reverse()
        } else {
            magnitude
        }
    }

    /// The value rounded to a multiple of `10^-scale` (`scale` may be negative)
    /// in direction `direction`.
    ///
    /// # Panics
    ///
    /// When the magnitude of `scale` does not fit in a `u32`.
    #[must_use]
    pub fn round_to_scale(&self, scale: i64, direction: Direction) -> Self {
        let power = |exponent: i64| {
            Natural::from_u128(1).mul_pow10(u32::try_from(exponent).expect("a small exponent"))
        };
        let (scaled, divisor) = if scale >= 0 {
            (self.numerator.mul(&power(scale)), self.denominator.clone())
        } else {
            (self.numerator.clone(), self.denominator.mul(&power(-scale)))
        };
        let (lower, remainder) = scaled.div_rem(&divisor);
        let negative = self.negative && !self.numerator.is_zero();
        let take_upper = if remainder.is_zero() {
            false
        } else {
            let twice = remainder.shl(1);
            let nearer_upper = twice > divisor;
            let tie = twice == divisor;
            match direction {
                Direction::TowardZero => false,
                Direction::AwayFromZero => true,
                Direction::Floor => negative,
                Direction::Ceiling => !negative,
                Direction::HalfEven => nearer_upper || (tie && lower.is_odd()),
                Direction::HalfAwayFromZero => nearer_upper || tie,
                Direction::HalfTowardZero => nearer_upper,
                Direction::HalfCeiling => nearer_upper || (tie && !negative),
                Direction::HalfFloor => nearer_upper || (tie && negative),
            }
        };
        let count = if take_upper {
            lower.add(&Natural::from_u128(1))
        } else {
            lower
        };
        if scale >= 0 {
            Self::new(negative, count, power(scale))
        } else {
            Self::new(negative, count.mul(&power(-scale)), Natural::from_u128(1))
        }
    }

    /// [`Self::to_canonical_decimal`] for a value whose expansion the caller knows
    /// terminates (a sum, difference, product or truncated quotient of decimals).
    ///
    /// # Panics
    ///
    /// When the expansion does not terminate.
    #[must_use]
    pub fn canonical_terminating(&self) -> String {
        self.to_canonical_decimal()
            .expect("the decimal expansion of the value terminates")
    }

    /// The XSD 1.1 canonical `xsd:decimal` lexical form of the value, or `None`
    /// when its decimal expansion does not terminate: digits with no leading
    /// zero, a `.` and the fraction only when the value is not an integer, the
    /// fraction with no trailing zero, and a `-` only for a nonzero negative.
    ///
    /// # Panics
    ///
    /// When the expansion has more digits than a `u32` counts.
    #[must_use]
    pub fn to_canonical_decimal(&self) -> Option<String> {
        // In lowest terms the expansion terminates exactly when the denominator
        // is 2^a · 5^b, and then it has max(a, b) fractional digits.
        let divisor = self.numerator.gcd(&self.denominator);
        let (numerator, _) = self.numerator.div_rem(&divisor);
        let (denominator, _) = self.denominator.div_rem(&divisor);
        let twos = denominator.trailing_zeros();
        let mut rest = denominator.shr(twos);
        let mut fives = 0_u64;
        loop {
            let (quotient, remainder) = rest.div_small(5);
            if remainder != 0 || rest.is_zero() {
                break;
            }
            rest = quotient;
            fives += 1;
        }
        if rest != Natural::from_u128(1) {
            return None;
        }
        let places = twos.max(fives);
        let (quotient, remainder) = numerator
            .mul_pow10(u32::try_from(places).expect("a small scale"))
            .div_rem(&denominator);
        assert!(
            remainder.is_zero(),
            "a terminating expansion divides exactly"
        );
        let places = usize::try_from(places).expect("a small scale");
        let text = quotient.to_decimal_string();
        let (whole, fraction) = if text.len() > places {
            text.split_at(text.len() - places)
        } else {
            ("0", text.as_str())
        };
        let pad = places.saturating_sub(text.len());
        let mut fraction_text = "0".repeat(pad);
        fraction_text.push_str(fraction);
        let fraction_text = fraction_text.trim_end_matches('0');
        let sign = if self.negative && !quotient.is_zero() {
            "-"
        } else {
            ""
        };
        Some(if fraction_text.is_empty() {
            format!("{sign}{whole}")
        } else {
            format!("{sign}{whole}.{fraction_text}")
        })
    }
}
