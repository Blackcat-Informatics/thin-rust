// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Exact conversion among the three floating-point widths, on bits alone.
//! No conversion instruction runs, so no target can quiet a NaN.

/// Fraction bits of a double.
const FRACTION: u64 = 52;
const FRACTION_MASK: u64 = (1 << FRACTION) - 1;
/// Exponent bias of a double.
const BIAS: u64 = 1023;
/// Biased exponent of the infinities and NaNs of a double.
const SPECIAL: u64 = 0x7ff;
const SIGN: u64 = 1 << 63;

/// A floating-point value, held as the 64 bits of a double.
///
/// Equality is equality of bits, so `-0.0` differs from `0.0` and each NaN
/// equals itself alone. No operation changes a sign, a payload or the
/// signalling state of a NaN.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Float(u64);

impl Float {
    /// The value with these IEEE 754 `binary64` bits.
    #[must_use]
    pub const fn from_bits(bits: u64) -> Self {
        Self(bits)
    }

    /// The IEEE 754 `binary64` bits of the value.
    #[must_use]
    pub const fn to_bits(self) -> u64 {
        self.0
    }

    /// The value of a double, with its exact bits.
    #[must_use]
    pub fn from_f64(value: f64) -> Self {
        Self(value.to_bits())
    }

    /// The value as a double, with its exact bits.
    #[must_use]
    pub fn to_f64(self) -> f64 {
        f64::from_bits(self.0)
    }

    pub(crate) const fn from_half(bits: u64) -> Self {
        Self(widen(bits, HALF))
    }

    pub(crate) const fn from_single(bits: u64) -> Self {
        Self(widen(bits, SINGLE))
    }

    /// The bits of the half that widens to this value, if there is one.
    pub(crate) const fn half(self) -> Option<u64> {
        narrow(self.0, HALF)
    }

    /// The bits of the single that widens to this value, if there is one.
    pub(crate) const fn single(self) -> Option<u64> {
        narrow(self.0, SINGLE)
    }

    /// The one representative of the values that are equal as map keys: zero
    /// without a sign, with optional legacy NaN equivalence.
    pub(crate) fn as_key(self, policy: crate::NaNKeyPolicy) -> Self {
        let magnitude = self.0 & !SIGN;
        let infinity = SPECIAL << FRACTION;
        if magnitude == 0 || (policy == crate::NaNKeyPolicy::IgnoreSign && magnitude > infinity) {
            Self(magnitude)
        } else {
            self
        }
    }
}

/// The layout of a narrower width.
#[derive(Clone, Copy)]
struct Layout {
    /// Fraction bits.
    fraction: u64,
    /// Biased exponent of the infinities and NaNs.
    special: u64,
}

const HALF: Layout = Layout {
    fraction: 10,
    special: 0x1f,
};
const SINGLE: Layout = Layout {
    fraction: 23,
    special: 0xff,
};

impl Layout {
    const fn bias(self) -> u64 {
        self.special >> 1
    }

    const fn sign(self) -> u64 {
        (self.special + 1) << self.fraction
    }

    /// Biased exponent in a double where the subnormals of this width begin.
    const fn floor(self) -> u64 {
        BIAS - self.bias()
    }
}

const fn widen(bits: u64, from: Layout) -> u64 {
    let sign = if bits & from.sign() == 0 { 0 } else { SIGN };
    let exponent = bits >> from.fraction & from.special;
    let fraction = bits & ((1 << from.fraction) - 1);
    let shift = FRACTION - from.fraction;
    let (exponent, fraction) = if exponent == from.special {
        (SPECIAL, fraction << shift)
    } else if exponent != 0 {
        (exponent + from.floor(), fraction << shift)
    } else if fraction == 0 {
        (0, 0)
    } else {
        // A subnormal: its leading one becomes the implicit bit.
        let lead = fraction.ilog2() as u64;
        let exponent = from.floor() + 1 + lead - from.fraction;
        (exponent, fraction << (FRACTION - lead) & FRACTION_MASK)
    };
    sign | exponent << FRACTION | fraction
}

/// Give the narrower bits only where [`widen`] restores every bit.
const fn narrow(bits: u64, to: Layout) -> Option<u64> {
    let sign = if bits & SIGN == 0 { 0 } else { to.sign() };
    let exponent = bits >> FRACTION & SPECIAL;
    let fraction = bits & FRACTION_MASK;
    let (exponent, significand, shift) = if exponent == SPECIAL {
        (to.special, fraction, FRACTION - to.fraction)
    } else if exponent == 0 {
        // The subnormals of a double lie below those of every narrower width.
        return if fraction == 0 { Some(sign) } else { None };
    } else if exponent > BIAS + to.bias() {
        return None;
    } else if exponent > to.floor() {
        (exponent - to.floor(), fraction, FRACTION - to.fraction)
    } else {
        // A subnormal of the narrower width: the leading one becomes explicit.
        let shift = FRACTION + 1 + to.floor() - to.fraction - exponent;
        if shift > FRACTION {
            return None;
        }
        (0, 1 << FRACTION | fraction, shift)
    };
    if significand & ((1 << shift) - 1) != 0 {
        return None;
    }
    Some(sign | exponent << to.fraction | significand >> shift)
}
