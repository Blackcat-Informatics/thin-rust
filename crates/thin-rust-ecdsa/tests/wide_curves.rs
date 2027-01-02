// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Verification on P-384 and P-521: a signature of OpenSSL passes, and each
//! key and each signature that the contract refuses gets its refusal.

#![forbid(unsafe_code)]

#[path = "support/openssl.rs"]
mod openssl;

use thin_rust_ecdsa::{KeyError, VerifyError, p384, p521};

const MESSAGE: &[u8] = b"a message";

/// The prime of the field of P-384 and the order of its group, from SEC 2.
const P384_FIELD: &str = "fffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffeffffffff0000000000000000ffffffff";
const P384_ORDER: &str = "ffffffffffffffffffffffffffffffffffffffffffffffffc7634d81f4372ddf581a0db248b0a77aecec196accc52973";

/// The prime of the field of P-521 and the order of its group, from SEC 2.
const P521_FIELD: &str = "01ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff";
const P521_ORDER: &str = "01fffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffa51868783bf2f966b7fcc0148f709a5d03bb5c9b8899c47aebb6fb71e91386409";

#[expect(clippy::expect_used, reason = "a case fails by a panic")]
fn bytes(hex: &str) -> Vec<u8> {
    thin_rust_hex::decode(hex).expect("hexadecimal digits")
}

/// `body` under `tag` with its length in DER.
#[expect(clippy::expect_used, reason = "a case fails by a panic")]
fn der(tag: u8, body: &[u8]) -> Vec<u8> {
    let length = body.len().to_be_bytes();
    let digits = &length[body.len().leading_zeros() as usize / 8..];
    let mut out = vec![tag];
    match u8::try_from(body.len()) {
        Ok(short) if short < 0x80 => out.push(short),
        _ => {
            out.push(0x80 | u8::try_from(digits.len()).expect("a short length"));
            out.extend_from_slice(digits);
        }
    }
    out.extend_from_slice(body);
    out
}

/// Declares the cases of one curve, whose integers take `$width` bytes.
macro_rules! curve {
    ($names:ident, $curve:ident, $width:literal, $key:expr, $signature:expr, $field:expr, $order:expr) => {
        mod $names {
            use super::*;
            use thin_rust_ecdsa::$curve::{Signature, VerifyingKey};

            #[test]
            fn a_signature_of_openssl_verifies() {
                let encoded = bytes($key);
                let key = VerifyingKey::from_uncompressed(&encoded).expect("a key");
                assert_eq!(key.to_uncompressed().as_slice(), encoded);
                let signature = Signature::from_der(&bytes($signature)).expect("a signature");
                assert_eq!(key.verify(MESSAGE, &signature), Ok(()));
                assert_eq!(
                    key.verify(b"another", &signature),
                    Err(VerifyError::Mismatch)
                );
            }

            #[test]
            fn a_key_off_the_curve_is_refused() {
                let encoded = bytes($key);
                let refusal = |bytes: &[u8]| VerifyingKey::from_uncompressed(bytes).map(|_| ());
                assert_eq!(
                    refusal(&encoded[..$width]),
                    Err(KeyError::InvalidLength {
                        expected: 1 + 2 * $width,
                        actual: $width
                    })
                );
                let long = [&encoded[..], &[0]].concat();
                assert_eq!(
                    refusal(&long),
                    Err(KeyError::InvalidLength {
                        expected: 1 + 2 * $width,
                        actual: 2 + 2 * $width
                    })
                );
                let mut compressed = encoded.clone();
                compressed[0] = 2;
                assert_eq!(
                    refusal(&compressed),
                    Err(KeyError::InvalidPrefix { prefix: 2 })
                );
                // Each coordinate in turn is the prime of the field.
                for at in [1, 1 + $width] {
                    let mut wide = encoded.clone();
                    wide[at..at + $width].copy_from_slice(&bytes($field));
                    assert_eq!(refusal(&wide), Err(KeyError::CoordinateOutOfRange));
                }
                let mut moved = encoded.clone();
                moved[2 * $width] ^= 1;
                assert_eq!(refusal(&moved), Err(KeyError::NotOnCurve));
            }

            #[test]
            fn an_integer_out_of_range_is_refused() {
                let key = VerifyingKey::from_uncompressed(&bytes($key)).expect("a key");
                let made = Signature::from_der(&bytes($signature)).expect("a signature");
                for (at, refusal) in [
                    (0, VerifyError::ROutOfRange),
                    ($width, VerifyError::SOutOfRange),
                ] {
                    for value in [vec![0; $width], bytes($order)] {
                        let mut changed = made.to_bytes();
                        changed[at..at + $width].copy_from_slice(&value);
                        let changed = Signature::from_bytes(&changed);
                        assert_eq!(key.verify(MESSAGE, &changed), Err(refusal));
                    }
                }
            }

            #[test]
            fn an_integer_of_more_bytes_than_the_order_is_refused() {
                // DER permits an integer of any length. The lengths here take
                // one byte, two and three.
                let short = der(0x02, &[1]);
                for bytes in [$width + 1, 127, 128, 255, 256, 70_000] {
                    let mut long = vec![0; bytes];
                    long[0] = 1;
                    let long = der(0x02, &long);
                    for (first, second, refusal) in [
                        (&long, &short, VerifyError::ROutOfRange),
                        (&short, &long, VerifyError::SOutOfRange),
                    ] {
                        let signature = der(0x30, &[&first[..], &second[..]].concat());
                        assert_eq!(Signature::from_der(&signature), Err(refusal));
                    }
                }
            }
        }
    };
}

curve!(
    on_p384,
    p384,
    48,
    openssl::P384_KEY,
    openssl::P384_SIGNATURE,
    P384_FIELD,
    P384_ORDER
);
curve!(
    on_p521,
    p521,
    66,
    openssl::P521_KEY,
    openssl::P521_SIGNATURE,
    P521_FIELD,
    P521_ORDER
);

#[test]
fn only_the_one_der_form_of_a_signature_is_read() {
    let one = |value: u8| {
        let mut bytes = [0; 96];
        bytes[47] = value;
        bytes[95] = 1;
        p384::Signature::from_bytes(&bytes)
    };
    assert_eq!(
        p384::Signature::from_der(&[0x30, 0x06, 0x02, 0x01, 0x01, 0x02, 0x01, 0x01]),
        Ok(one(1))
    );
    // A zero stands before a byte whose top bit is set, and is no digit.
    assert_eq!(
        p384::Signature::from_der(&[0x30, 0x07, 0x02, 0x02, 0x00, 0x80, 0x02, 0x01, 0x01]),
        Ok(one(0x80))
    );
    let refused: [&[u8]; 13] = [
        // Nothing, and a sequence that ends early.
        &[],
        &[0x30, 0x06, 0x02, 0x01, 0x01, 0x02, 0x01],
        // Another tag than that of a sequence or of an integer.
        &[0x31, 0x06, 0x02, 0x01, 0x01, 0x02, 0x01, 0x01],
        &[0x30, 0x06, 0x03, 0x01, 0x01, 0x02, 0x01, 0x01],
        // A length in two bytes that fits one, of the sequence and of an integer.
        &[0x30, 0x81, 0x06, 0x02, 0x01, 0x01, 0x02, 0x01, 0x01],
        &[0x30, 0x07, 0x02, 0x81, 0x01, 0x01, 0x02, 0x01, 0x01],
        // A length with a zero byte before it, and one of no stated length.
        &[0x30, 0x82, 0x00, 0x06, 0x02, 0x01, 0x01, 0x02, 0x01, 0x01],
        &[0x30, 0x80, 0x02, 0x01, 0x01, 0x02, 0x01, 0x01, 0x00, 0x00],
        // An integer of no bytes, a negative one and one with a zero it does not need.
        &[0x30, 0x05, 0x02, 0x00, 0x02, 0x01, 0x01],
        &[0x30, 0x06, 0x02, 0x01, 0x80, 0x02, 0x01, 0x01],
        &[0x30, 0x07, 0x02, 0x02, 0x00, 0x01, 0x02, 0x01, 0x01],
        // A byte after the second integer, inside the sequence and after it.
        &[0x30, 0x07, 0x02, 0x01, 0x01, 0x02, 0x01, 0x01, 0x00],
        &[0x30, 0x06, 0x02, 0x01, 0x01, 0x02, 0x01, 0x01, 0x00],
    ];
    for der in refused {
        assert_eq!(
            p384::Signature::from_der(der),
            Err(VerifyError::InvalidEncoding),
            "{der:02x?}"
        );
        assert_eq!(
            p521::Signature::from_der(der),
            Err(VerifyError::InvalidEncoding),
            "{der:02x?}"
        );
    }
}
