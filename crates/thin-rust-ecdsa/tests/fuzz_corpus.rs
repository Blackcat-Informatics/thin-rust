// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The deterministic corpus of the fuzz target, run by the ordinary gate.

#![forbid(unsafe_code)]

pub mod fuzz_check;

use fuzz_check::check;
use thin_rust_ecdsa::{p256, secp256k1};

/// The big-endian bytes of a number, from its upper and its lower half.
fn number(upper: u128, lower: u128) -> [u8; 32] {
    let mut bytes = [0; 32];
    bytes[..16].copy_from_slice(&upper.to_be_bytes());
    bytes[16..].copy_from_slice(&lower.to_be_bytes());
    bytes
}

/// Checks each form of a key at the edges of the field, then a key of the curve with each
/// pair of numbers at the edges of the order.
fn edges(field: (u128, u128), order: (u128, u128), key: &[u8; 33]) {
    let around = |(upper, lower): (u128, u128)| {
        [
            number(0, 0),
            number(0, 1),
            number(upper, lower - 1),
            number(upper, lower),
            number(upper, lower + 1),
        ]
    };
    for x in around(field) {
        for form in [0, 2, 3, 4] {
            check(&[&[form][..], &x, &[1; 64], &[0, 0], b"message"].concat());
        }
    }
    for r in around(order) {
        for s in around(order) {
            check(&[&key[..], &r, &s, &[0, 0], b"message"].concat());
        }
    }
}

#[test]
fn keys_and_signatures_are_read_or_refused_at_their_edges() {
    let secret = [7; 32];
    let key = p256::SigningKey::from_bytes(&secret).map(|key| key.verifying_key().to_bytes());
    edges(
        (0xffff_ffff_0000_0001_0000_0000_0000_0000, u128::MAX >> 32),
        (
            0xffff_ffff_0000_0000_ffff_ffff_ffff_ffff,
            0xbce6_faad_a717_9e84_f3b9_cac2_fc63_2551,
        ),
        &key.unwrap_or_else(|error| panic!("{error:?}")),
    );
    let key = secp256k1::SigningKey::from_bytes(&secret).map(|key| key.verifying_key().to_bytes());
    edges(
        (u128::MAX, 0xffff_ffff_ffff_ffff_ffff_fffe_ffff_fc2f),
        (u128::MAX - 1, 0xbaae_dce6_af48_a03b_bfd2_5e8c_d036_4141),
        &key.unwrap_or_else(|error| panic!("{error:?}")),
    );
    // A signature that the crate makes, with each of its bytes changed.
    for at in 0..64 {
        for change in [1, 0x80] {
            check(&[&[2; 33][..], &[0; 64], &[at, change], b"message"].concat());
        }
    }
}
