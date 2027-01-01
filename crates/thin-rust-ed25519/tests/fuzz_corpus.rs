// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The deterministic corpus of the fuzz target, run by the ordinary gate.

#![forbid(unsafe_code)]

pub mod fuzz_check;

use fuzz_check::check;

/// The little-endian bytes of a number, from its upper and its lower half.
fn number(upper: u128, lower: u128) -> [u8; 32] {
    let mut bytes = [0; 32];
    bytes[..16].copy_from_slice(&lower.to_le_bytes());
    bytes[16..].copy_from_slice(&upper.to_le_bytes());
    bytes
}

#[test]
fn keys_and_signatures_are_read_or_refused_at_their_edges() {
    // The field has 2^255 - 19 elements. The order of the group is 2^252 and a rest.
    let (field, order) = (u128::MAX >> 1, 1 << 124);
    let rest = 0x14de_f9de_a2f7_9cd6_5812_631a_5cf5_d3ed;
    let points = [
        number(0, 0),
        number(0, 1),
        number(0, 2),
        number(field, u128::MAX - 19),
        number(field, u128::MAX - 18),
        number(field, u128::MAX - 17),
        number(field, u128::MAX),
    ];
    let scalars = [
        number(0, 0),
        number(0, 1),
        number(order, rest - 1),
        number(order, rest),
        number(order, rest + 1),
        number(u128::MAX, u128::MAX),
    ];
    for mut point in points {
        for sign in [0, 0x80] {
            point[31] = point[31] & 0x7f | sign;
            for scalar in scalars {
                check(&[&point[..], &point, &scalar, &[0, 0], b"message"].concat());
            }
        }
    }
    // A signature that the crate makes, with each of its bytes changed.
    for at in 0..64 {
        for change in [1, 0x80] {
            check(&[&[7; 32][..], &[0; 64], &[at, change], b"message"].concat());
        }
    }
}
