// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The published vectors of both functions.
//!
//! The values are those of RFC 4231, section 4, RFC 7914, section 11, and the reference
//! vectors that SLIP-0039 names. No valid vector of the latter for a secret of 32 bytes
//! has an iteration count of 5000. The two tests hold the same lengths of password, salt
//! and output at 2500 and at 20,000.

#![forbid(unsafe_code)]

use thin_rust_hmac::{Hmac, hmac, pbkdf2};

fn hex<const N: usize>(text: &str) -> [u8; N] {
    let mut bytes = [0; N];
    assert_eq!(thin_rust_hex::decode_to_slice(text, &mut bytes), Ok(N));
    bytes
}

fn derive<const N: usize>(password: &[u8], salt: &[u8], iterations: u32) -> [u8; N] {
    let mut out = [0; N];
    assert_eq!(pbkdf2(password, salt, iterations, &mut out), Ok(()));
    out
}

/// Every test case of RFC 4231 for SHA-256: keys shorter than a block and longer than
/// one, messages within a block and beyond it, and a code cut to 16 bytes.
#[test]
fn the_vectors_of_rfc_4231_hold() {
    let mut counted = [0; 25];
    for (byte, value) in counted.iter_mut().zip(1..) {
        *byte = value;
    }
    let cases: [(&[u8], &[u8], &str); 7] = [
        (
            &[0x0b; 20],
            b"Hi There",
            "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7",
        ),
        (
            b"Jefe",
            b"what do ya want for nothing?",
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843",
        ),
        (
            &[0xaa; 20],
            &[0xdd; 50],
            "773ea91e36800e46854db8ebd09181a72959098b3ef8c122d9635514ced565fe",
        ),
        (
            &counted,
            &[0xcd; 50],
            "82558a389a443c0ea4cc819899f2083a85f0faa3e578f8077a2e3ff46729665b",
        ),
        (
            &[0x0c; 20],
            b"Test With Truncation",
            "a3b6167473100ee06e0c796c2955552b",
        ),
        (
            &[0xaa; 131],
            b"Test Using Larger Than Block-Size Key - Hash Key First",
            "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54",
        ),
        (
            &[0xaa; 131],
            b"This is a test using a larger than block-size key and a larger than block-size \
              data. The key needs to be hashed before being used by the HMAC algorithm.",
            "9b09ffa71b942fcb27635fbcd5b0e944bfdc63644f0713938a7f51535c3a35e2",
        ),
    ];
    for (number, (key, message, expected)) in (1..).zip(cases) {
        let mut code = [0; 32];
        let len = expected.len() / 2;
        assert_eq!(
            thin_rust_hex::decode_to_slice(expected, &mut code[..len]),
            Ok(len)
        );
        assert_eq!(hmac(key, message)[..len], code[..len], "test case {number}");
    }
}

/// A message in parts gives the code of the whole, wherever it is split, for a key
/// that fills the block and for one beside that length.
#[test]
fn a_message_in_parts_gives_the_code_of_the_whole() {
    let message = [0x5a; 150];
    for len in [0, 63, 64, 65] {
        let key = &[0xc3; 65][..len];
        let keyed = Hmac::new(key);
        let whole = hmac(key, &message);
        for split in [0, 1, 55, 56, 64, 128, 150] {
            let mut state = keyed.clone();
            state.update(&message[..split]);
            state.update(&message[split..]);
            assert_eq!(state.finalize(), whole, "a key of {len}, split at {split}");
        }
    }
}

#[test]
fn the_vectors_of_rfc_7914_hold() {
    let one = "55ac046e56e3089fec1691c22544b605f94185216dde0465e68b9d57c20dacbc\
               49ca9cccf179b645991664b39d77ef317c71b845b1e30bd509112041d3a19783";
    assert_eq!(derive(b"passwd", b"salt", 1), hex::<64>(one));
    let many = "4ddcd8f60b98be21830cee5ef22701f9641a4418d04c0414aeff08876b34ab56\
                a1d425a1225833549adb841b51c9b3176a272bdebba1d078478f62b397f33c8d";
    assert_eq!(derive(b"Password", b"NaCl", 80_000), hex::<64>(many));
}

/// The last block of an output is cut and no byte beside it differs.
#[test]
fn a_shorter_output_is_the_beginning_of_a_longer_one() {
    let whole: [u8; 96] = derive(b"password", b"salt", 3);
    for len in [0, 1, 31, 32, 33, 64, 95] {
        let mut out = [0; 96];
        assert_eq!(pbkdf2(b"password", b"salt", 3, &mut out[..len]), Ok(()));
        assert_eq!(out[..len], whole[..len]);
        assert_eq!(out[len..], [0; 96][len..]);
    }
}

/// The product of two elements of the field that SLIP-0039 shares its secrets over.
fn product(mut a: u8, b: u8) -> u8 {
    let mut sum = 0;
    for bit in 0..8 {
        if b >> bit & 1 == 1 {
            sum ^= a;
        }
        a = a << 1 ^ if a >> 7 == 1 { 0x1b } else { 0 };
    }
    sum
}

/// The decryption of SLIP-0039 for a secret of 32 bytes and an extendable backup:
/// four rounds with a password of one round byte and the passphrase, a salt of
/// 16 bytes and an output of 16 bytes.
fn decrypt(secret: [u8; 32], iterations: u32) -> [u8; 32] {
    let (left, right) = secret.split_at(16);
    let (mut left, mut right) = (left.to_vec(), right.to_vec());
    for round in [3, 2, 1, 0] {
        let password = [&[round], b"TREZOR".as_slice()].concat();
        let key: [u8; 16] = derive(&password, &right, iterations);
        for (byte, key) in left.iter_mut().zip(key) {
            *byte ^= key;
        }
        (left, right) = (right, left);
    }
    let mut out = [0; 32];
    out[..16].copy_from_slice(&right);
    out[16..].copy_from_slice(&left);
    out
}

/// Reference vector 45, "Extendable basic sharing 2-of-3 (256 bits)". Its two shares
/// give the encrypted secret and the digest share. The first 4 bytes of the latter are
/// those of the HMAC under its other 28 bytes, and 4 rounds of 2500 iterations give the
/// master secret.
#[test]
fn the_share_digest_and_the_encryption_of_slip_0039_hold() {
    // Values at the member indexes 2 and 0.
    let two: [u8; 32] = hex("daef18f6bfd2792749905e41a402dae0365bc2434e455226096a99f941d203bf");
    let zero: [u8; 32] = hex("b4290e56271e919a44596794aef75071b07536ee113e1529299a08b19190ed81");
    // The line through both points, where 0x8d is the inverse of the distance 2.
    let at = |x: u8| -> [u8; 32] {
        let (of_two, of_zero) = (product(x, 0x8d), product(x ^ 2, 0x8d));
        core::array::from_fn(|k| product(two[k], of_two) ^ product(zero[k], of_zero))
    };
    let (secret, digest) = (at(255), at(254));
    assert_eq!(hmac(&digest[4..], &secret)[..4], digest[..4]);
    assert_eq!(
        decrypt(secret, 2500),
        hex("8dc652d6d6cd370d8c963141f6d79ba440300f25c467302c1d966bff8f62300d")
    );
}

/// Reference vector 44, "Valid extendable mnemonic without sharing (256 bits)". Its one
/// share is the encrypted secret, with 4 rounds of 20,000 iterations.
#[test]
fn the_encryption_of_slip_0039_holds_at_a_higher_count() {
    let secret = hex("6b6b8928127943557885034b146d4dcecade143e9fe23eb43c85b9be2c3d50a2");
    assert_eq!(
        decrypt(secret, 20_000),
        hex("8340611602fe91af634a5f4608377b5235fa2d757c51d720c0c7656249a3035f")
    );
}
