// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The exact rational oracle against values computed by hand.

#![forbid(unsafe_code)]
#![expect(clippy::expect_used, reason = "a case fails by a panic")]

use thin_rust_testkit::exact::{Natural, Rational};

fn rounding_matches_hand_computed_values() {
    // 1 + 2^-24 is a `binary32` tie: even is 1.
    let tie = Rational::from_f64(1.0 + f64::from(2_f32.powi(-24)));
    assert_eq!(tie.to_f32().to_bits(), 1.0_f32.to_bits());
    // 1 + 3 × 2^-25 is above it.
    let above = Rational::parse("1.0000000894069671630859375").expect("a numeral");
    assert_eq!(above.to_f32(), 1.000_000_1);
    assert_eq!(Rational::parse("0.1").expect("0.1").to_f64(), 0.1);
    assert_eq!(Rational::parse("0.1").expect("0.1").to_f32(), 0.1_f32);
    // Halfway between the largest float and 2^128: ties to even overflow.
    let max_tie = Rational::from_f64(3.402_823_567_797_336_6e38);
    assert_eq!(max_tie.to_f32(), f32::INFINITY);
    // Half the smallest subnormal ties to zero; anything above it does not.
    assert_eq!(Rational::from_f64(2_f64.powi(-150)).to_f32().to_bits(), 0);
    assert_eq!(
        Rational::from_f64(f64::from_bits(2_f64.powi(-150).to_bits() + 1))
            .to_f32()
            .to_bits(),
        1
    );
    assert_eq!(
        Rational::from_f64(-0.0).to_f32().to_bits(),
        (-0.0_f32).to_bits()
    );
    assert_eq!(
        Rational::from_i128(i128::MAX).to_f64(),
        2_f64.powi(127),
        "i128::MAX rounds up to 2^127"
    );
    let tie = Rational::parse("0.0000057220458984375").expect("a numeral");
    assert!(
        tie.round_to_scale_ties_toward_zero(18)
            .value_eq(&Rational::from_decimal(5_722_045_898_437, 18))
    );
    let negative = Rational::parse("-0.0000057220458984375").expect("a numeral");
    assert!(
        negative
            .round_to_scale_ties_toward_zero(18)
            .value_eq(&Rational::from_decimal(-5_722_045_898_437, 18))
    );
    let above = Rational::parse("0.00000572204589843751").expect("a numeral");
    assert!(
        above
            .round_to_scale_ties_toward_zero(18)
            .value_eq(&Rational::from_decimal(5_722_045_898_438, 18))
    );
}

fn unrepresentable_decimal_exponent_is_refused_without_panicking() {
    assert!(Rational::parse("1.0e-9223372036854775808").is_none());
    assert!(Rational::parse("1e-9223372036854775808").is_none());
    assert!(
        Rational::parse("-1.0e-2")
            .is_some_and(|value| value.value_eq(&Rational::from_decimal(-1, 2)))
    );
}

fn truncation_discards_the_fraction_toward_zero() {
    let cases = [
        ("2.9", Some(2)),
        ("-2.9", Some(-2)),
        ("-0.5", Some(0)),
        ("0.999", Some(0)),
        ("-170141183460469231731687303715884105728", Some(i128::MIN)),
        (
            "-170141183460469231731687303715884105728.9",
            Some(i128::MIN),
        ),
        ("-170141183460469231731687303715884105729", None),
        ("170141183460469231731687303715884105727.5", Some(i128::MAX)),
        ("170141183460469231731687303715884105728", None),
    ];
    for (numeral, expected) in cases {
        let value = Rational::parse(numeral).expect("a numeral");
        assert_eq!(value.truncate_toward_zero(), expected, "{numeral}");
    }
}

fn the_naturals_divide_exactly() {
    let a = Natural::from_u128(u128::MAX).mul(&Natural::from_u128(12_345));
    let (q, r) = a.div_rem(&Natural::from_u128(12_345));
    assert_eq!(q.to_u128(), Some(u128::MAX));
    assert!(r.is_zero());
    let (q, r) = Natural::from_u128(1_000_003).div_rem(&Natural::from_u128(1_000));
    assert_eq!((q.to_u128(), r.to_u128()), (Some(1_000), Some(3)));
}

thin_rust_testkit::harness_main!(
    rounding_matches_hand_computed_values,
    unrepresentable_decimal_exponent_is_refused_without_panicking,
    truncation_discards_the_fraction_toward_zero,
    the_naturals_divide_exactly,
);
