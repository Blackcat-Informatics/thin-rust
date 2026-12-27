// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Plain arithmetic for the tests: 256-bit numbers modulo any `m`, by addition
//! and subtraction alone. It shares no code with the crate.

use std::vec::Vec;

use thin_rust_testkit::rng::SplitMix64;

pub(crate) type Number = [u64; 4];

pub(crate) const ZERO: Number = [0; 4];
pub(crate) const ONE: Number = small(1);

pub(crate) const fn small(value: u64) -> Number {
    [value, 0, 0, 0]
}

fn add(a: Number, b: Number) -> (Number, bool) {
    let mut sum = ZERO;
    let mut carry = 0;
    for i in 0..4 {
        let wide = u128::from(a[i]) + u128::from(b[i]) + carry;
        sum[i] = u64::try_from(wide & u128::from(u64::MAX)).unwrap();
        carry = wide >> 64;
    }
    (sum, carry == 1)
}

/// `a − b` modulo `2^256`, as `a + !b + 1`.
fn take(a: Number, b: Number) -> Number {
    add(add(a, b.map(|word| !word)).0, ONE).0
}

pub(crate) fn less(a: Number, b: Number) -> bool {
    a.iter().rev().lt(b.iter().rev())
}

/// `a + b` for `a` and `b` below `m`.
pub(crate) fn add_mod(a: Number, b: Number, m: Number) -> Number {
    let (sum, carry) = add(a, b);
    if carry || !less(sum, m) {
        take(sum, m)
    } else {
        sum
    }
}

pub(crate) fn sub_mod(a: Number, b: Number, m: Number) -> Number {
    if less(a, b) {
        take(add(a, m).0, b)
    } else {
        take(a, b)
    }
}

/// The digits of `words` from the highest, taken into a remainder modulo `m`.
pub(crate) fn reduce(words: &[u64], m: Number) -> Number {
    let mut rest = ZERO;
    for word in words.iter().rev() {
        for bit in (0..64).rev() {
            rest = add_mod(rest, rest, m);
            rest = add_mod(rest, small(word >> bit & 1), m);
        }
    }
    rest
}

pub(crate) fn mul_mod(a: Number, b: Number, m: Number) -> Number {
    let a = reduce(&a, m);
    let mut product = ZERO;
    for bit in (0..256).rev() {
        product = add_mod(product, product, m);
        if b[bit / 64] >> (bit % 64) & 1 == 1 {
            product = add_mod(product, a, m);
        }
    }
    product
}

pub(crate) fn pow_mod(a: Number, power: Number, m: Number) -> Number {
    let mut result = ONE;
    for bit in (0..256).rev() {
        result = mul_mod(result, result, m);
        if power[bit / 64] >> (bit % 64) & 1 == 1 {
            result = mul_mod(result, a, m);
        }
    }
    result
}

/// A decimal number below `2^256`.
pub(crate) fn decimal(digits: &str) -> Number {
    let mut number = ZERO;
    for digit in digits.bytes() {
        let twice = add(number, number).0;
        let eight = add(add(twice, twice).0, add(twice, twice).0).0;
        number = add(add(eight, twice).0, small(u64::from(digit - b'0'))).0;
    }
    number
}

/// `2^exponent + b`.
pub(crate) fn power_of_two_plus(exponent: usize, b: Number) -> Number {
    let mut power = ZERO;
    power[exponent / 64] = 1 << (exponent % 64);
    add(power, b).0
}

pub(crate) fn p() -> Number {
    take(power_of_two_plus(255, ZERO), small(19))
}

pub(crate) fn order() -> Number {
    power_of_two_plus(252, decimal("27742317777372353535851937790883648493"))
}

/// Numbers where a carry or a comparison turns, and then others.
pub(crate) fn numbers(count: usize, seed: u64) -> Vec<Number> {
    let mut stream = SplitMix64::new(seed);
    let ones = [u64::MAX; 4];
    let mut numbers = Vec::from([
        ZERO,
        ONE,
        ones,
        take(ones, small(37)),
        take(ones, small(38)),
        power_of_two_plus(255, ZERO),
        take(power_of_two_plus(255, ZERO), ONE),
        p(),
        take(p(), ONE),
        add(p(), ONE).0,
        add(p(), p()).0,
        order(),
        take(order(), ONE),
        add(order(), ONE).0,
        [u64::MAX, 0, u64::MAX, 0],
        [0, u64::MAX, 0, u64::MAX],
        power_of_two_plus(128, ZERO),
        take(power_of_two_plus(128, ZERO), ONE),
    ]);
    numbers.extend((0..count).map(|_| core::array::from_fn(|_| stream.next_u64())));
    numbers
}
