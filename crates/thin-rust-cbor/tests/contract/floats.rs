// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The exact values and the shortest width of floats.

use thin_rust_cbor::Float::{self, Double, Half, Single};

#[test]
fn every_half_keeps_its_bits_through_a_double() {
    for bits in 0..=u16::MAX {
        let half = Half(bits);
        assert_eq!(Float::from(half.to_f64()).shortest(), half, "{bits:04x}");
    }
}

#[test]
fn widening_a_single_gives_the_value_of_the_language() {
    for value in [1.0, -0.0, f32::MIN_POSITIVE, f32::from_bits(1), f32::MAX] {
        let exact = f64::from(value).to_bits();
        assert_eq!(Float::from(value).to_f64().to_bits(), exact);
    }
}

/// The boundaries of each width: range, precision, subnormal numbers and the
/// payload of a NaN.
#[test]
fn a_float_takes_the_shortest_width_that_keeps_its_value() {
    let two = |power: i32| 2_f64.powi(power);
    for (value, shortest) in [
        // The examples of RFC 8949, sections 4.1 and 4.2.1.
        (5.5, Half(0x4580)),
        (5555.5, Single(0x45ad_9c00)),
        (1.5, Half(0x3e00)),
        (1_000_000.5, Single(0x4974_2408)),
        (65504.0, Half(0x7bff)),
        (65536.0, Single(0x4780_0000)),
        (1.0 + two(-10), Half(0x3c01)),
        (1.0 + two(-11), Single(0x3f80_1000)),
        (1.0 + two(-24), Double(0x3ff0_0000_1000_0000)),
        (two(-24), Half(1)),
        (two(-25), Single(0x3300_0000)),
        (3.0 * two(-25), Single(0x33c0_0000)),
        (two(-149), Single(1)),
        (two(-150), Double(0x3690_0000_0000_0000)),
        (two(128), Double(0x47f0_0000_0000_0000)),
        (f64::from_bits(1), Double(1)),
        (f64::from_bits(0x7ff8_0000_2000_0000), Single(0x7fc0_0001)),
        (
            f64::from_bits(0x7ff8_0000_1000_0000),
            Double(0x7ff8_0000_1000_0000),
        ),
        (f64::from_bits(0xfff0_0400_0000_0000), Half(0xfc01)),
    ] {
        assert_eq!(Float::from(value).shortest(), shortest, "{value:e}");
    }
}
