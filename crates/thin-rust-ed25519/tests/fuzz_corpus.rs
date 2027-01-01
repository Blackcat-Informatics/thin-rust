// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The deterministic corpus of the fuzz target, run by the ordinary gate.

#![forbid(unsafe_code)]

pub mod fuzz_check;

use fuzz_check::{ORDER, check};
use thin_rust_ed25519::{EncodedVerificationError, Signature, VerifyingKey};

/// The little-endian bytes of a number, from its upper and its lower half.
fn number(upper: u128, lower: u128) -> [u8; 32] {
    let mut bytes = [0; 32];
    bytes[..16].copy_from_slice(&lower.to_le_bytes());
    bytes[16..].copy_from_slice(&upper.to_le_bytes());
    bytes
}

#[test]
fn keys_and_signatures_are_read_or_refused_at_their_edges() {
    // The field has 2^255 - 19 elements. The first five points have small order.
    let field = u128::MAX >> 1;
    let points = [
        number(0, 0),
        number(0, 1),
        number(field, u128::MAX - 19),
        number(field, u128::MAX - 18),
        number(field, u128::MAX - 17),
        number(0, 2),
        number(field, u128::MAX),
    ];
    let (order, rest) = ORDER;
    let scalars = [
        number(0, 0),
        number(0, 1),
        number(order, rest - 1),
        number(order, rest),
        number(order, rest + 1),
        number(u128::MAX, u128::MAX),
    ];
    for (place, mut point) in points.into_iter().enumerate() {
        for sign in [0, 0x80] {
            point[31] = point[31] & 0x7f | sign;
            // The equation holds for some of these with `S` of zero.
            let signature =
                Signature::from_bytes(&[point, [0; 32]].concat().try_into().unwrap_or([1; 64]));
            let refusal = VerifyingKey::verify_encoded_strict(&point, b"message", &signature);
            assert_eq!(
                refusal == Err(EncodedVerificationError::SmallOrderKey),
                place < 5,
                "{point:x?}"
            );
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
