// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Exact conversions between the three widths. They work on bits, because a
//! conversion of the processor may change the payload of a NaN.

const FRACTION: u32 = 52;
const FRACTION_MASK: u64 = (1 << FRACTION) - 1;
const MAX: u64 = 0x7ff;
const BIAS: u64 = 1023;

/// An IEEE 754 number as its bits, so that negative zero and each NaN stay
/// distinct. Equality compares the width and the bits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Float {
    /// The bits of a `binary16` number.
    Half(u16),
    /// The bits of a `binary32` number.
    Single(u32),
    /// The bits of a `binary64` number.
    Double(u64),
}

impl Float {
    /// The same value as an `f64`. Each width fits exactly. The payload of a
    /// NaN keeps its place at the high end of the fraction.
    #[must_use]
    pub const fn to_f64(self) -> f64 {
        f64::from_bits(self.bits64())
    }

    /// The shortest width that holds the same value. A NaN takes a shorter
    /// width when only zero bits of its payload are lost.
    #[must_use]
    pub fn shortest(self) -> Self {
        let bits = self.bits64();
        if let Some(half) = HALF.narrow(bits).and_then(|bits| u16::try_from(bits).ok()) {
            Self::Half(half)
        } else if let Some(single) = SINGLE
            .narrow(bits)
            .and_then(|bits| u32::try_from(bits).ok())
        {
            Self::Single(single)
        } else {
            Self::Double(bits)
        }
    }

    const fn bits64(self) -> u64 {
        match self {
            Self::Half(bits) => HALF.widen(bits as u64),
            Self::Single(bits) => SINGLE.widen(bits as u64),
            Self::Double(bits) => bits,
        }
    }
}

impl From<f32> for Float {
    fn from(value: f32) -> Self {
        Self::Single(value.to_bits())
    }
}

impl From<f64> for Float {
    fn from(value: f64) -> Self {
        Self::Double(value.to_bits())
    }
}

/// The field widths of a format narrower than `binary64`.
struct Format {
    exponent: u32,
    fraction: u32,
}

const HALF: Format = Format {
    exponent: 5,
    fraction: 10,
};
const SINGLE: Format = Format {
    exponent: 8,
    fraction: 23,
};

impl Format {
    /// The largest exponent field, which marks infinity and NaN.
    const fn max(&self) -> u64 {
        (1 << self.exponent) - 1
    }

    const fn widen(&self, bits: u64) -> u64 {
        let offset = self.max() >> 1;
        let sign = bits >> (self.exponent + self.fraction) << 63;
        let exponent = bits >> self.fraction & self.max();
        let fraction = (bits << (FRACTION - self.fraction)) & FRACTION_MASK;
        let magnitude = if exponent == self.max() {
            MAX << FRACTION | fraction
        } else if exponent > 0 {
            (exponent + BIAS - offset) << FRACTION | fraction
        } else if fraction == 0 {
            0
        } else {
            // A subnormal number is normal in the widest format: its top bit becomes
            // the implicit one.
            let up = fraction.leading_zeros() + FRACTION - 63;
            (BIAS + 1 - offset - up as u64) << FRACTION | (fraction << up & FRACTION_MASK)
        };
        sign | magnitude
    }

    /// The bits in this format, unless the value needs a wider one.
    fn narrow(&self, bits: u64) -> Option<u64> {
        let offset = self.max() >> 1;
        let sign = bits >> 63 << (self.exponent + self.fraction);
        let exponent = bits >> FRACTION & MAX;
        let fraction = bits & FRACTION_MASK;
        let dropped = FRACTION - self.fraction;
        let (field, significand, dropped) = if exponent == MAX {
            (self.max(), fraction, dropped)
        } else if exponent + offset > BIAS {
            let field = exponent + offset - BIAS;
            if field >= self.max() {
                return None;
            }
            (field, fraction, dropped)
        } else if exponent == 0 && fraction == 0 {
            (0, 0, dropped)
        } else {
            // Below the normal range the implicit bit moves into the fraction.
            let below = u32::try_from(BIAS + 1 - offset - exponent).ok()?;
            if dropped + below > FRACTION {
                return None;
            }
            (0, 1 << FRACTION | fraction, dropped + below)
        };
        (significand.trailing_zeros() >= dropped)
            .then_some(sign | field << self.fraction | significand >> dropped)
    }
}
