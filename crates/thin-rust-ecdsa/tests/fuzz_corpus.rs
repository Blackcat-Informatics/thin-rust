// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The deterministic corpus of the fuzz target, run by the ordinary gate.

#![forbid(unsafe_code)]

pub mod fuzz_check;

#[path = "support/openssl.rs"]
mod openssl;

use fuzz_check::{P256_ORDER, P384_ORDER, P521_ORDER, SECP256K1_ORDER, check};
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
        P256_ORDER,
        &key.unwrap_or_else(|error| panic!("{error:?}")),
    );
    let key = secp256k1::SigningKey::from_bytes(&secret).map(|key| key.verifying_key().to_bytes());
    edges(
        (u128::MAX, 0xffff_ffff_ffff_ffff_ffff_fffe_ffff_fc2f),
        SECP256K1_ORDER,
        &key.unwrap_or_else(|error| panic!("{error:?}")),
    );
    // A signature that the crate makes, with each of its bytes changed.
    for at in 0..64 {
        for change in [1, 0x80] {
            check(&[&[2; 33][..], &[0; 64], &[at, change], b"message"].concat());
        }
    }
}

/// Checks a key with its signature in DER, with each byte of that signature changed, and
/// with each pair of numbers at the edges of the order.
fn wide_edges(key: &[u8], der: &[u8], order: &[u8]) {
    check(&[key, der].concat());
    for at in 0..der.len() {
        let mut changed = der.to_vec();
        changed[at] ^= 1;
        check(&[key, &changed].concat());
    }
    let last = order.len() - 1;
    let mut around = [
        vec![0; order.len()],
        vec![0; order.len()],
        order.to_vec(),
        order.to_vec(),
        order.to_vec(),
    ];
    around[1][last] = 1;
    around[2][last] -= 1;
    around[4][last] += 1;
    for r in &around {
        for s in &around {
            check(&[key, r, s, b"message"].concat());
        }
    }
    // A key that is no point, before a signature that is one.
    check(&[&[4][..], &key[..key.len() - 1], der].concat());
}

#[test]
fn wide_keys_and_signatures_are_read_or_refused_at_their_edges() {
    let decode = |text| thin_rust_hex::decode(text).unwrap_or_else(|error| panic!("{error:?}"));
    wide_edges(
        &decode(openssl::P384_KEY),
        &decode(openssl::P384_SIGNATURE),
        &P384_ORDER,
    );
    wide_edges(
        &decode(openssl::P521_KEY),
        &decode(openssl::P521_SIGNATURE),
        &P521_ORDER,
    );
}
