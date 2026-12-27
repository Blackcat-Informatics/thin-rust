// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Every refusal, in the order in which the checks apply.

#![forbid(unsafe_code)]

use std::collections::HashSet;

use thin_rust_ed25519::{
    EncodedVerificationError as Encoded, PUBLIC_KEY_LENGTH, SECRET_KEY_LENGTH, SIGNATURE_LENGTH,
    Signature, SignatureError as Refusal, SigningKey, VerifyingKey, x25519,
};
use thin_rust_error::ErrorValue;
use thin_rust_testkit::error_capture::Capture;

const MESSAGE: &[u8] = b"message";

/// The group order in little-endian bytes, by its definition in RFC 8032:
/// `2^252` and a number of 125 bits.
fn order() -> [u8; 32] {
    let mut order = [0; 32];
    let low = 27_742_317_777_372_353_535_851_937_790_883_648_493_u128;
    order[..16].copy_from_slice(&low.to_le_bytes());
    order[31] = 0x10;
    order
}

/// A small number, or `p` and a small number, as a `y` with a clear sign bit.
fn y(low: u8) -> [u8; 32] {
    let mut bytes = [0; 32];
    bytes[0] = low;
    bytes
}

fn p_plus(more: u8) -> [u8; 32] {
    let mut bytes = [0xff; 32];
    bytes[0] = 0xed + more;
    bytes[31] = 0x7f;
    bytes
}

fn negative(mut bytes: [u8; 32]) -> [u8; 32] {
    bytes[31] |= 0x80;
    bytes
}

/// `y = −1`, the point of order 2.
fn minus_one() -> [u8; 32] {
    let mut bytes = p_plus(0);
    bytes[0] -= 1;
    bytes
}

/// The two `y` of the points of order 8, which are the roots of
/// `d·y⁴ + 2·y² − 1` that belong to a point. A unit test derives them.
const EIGHTH: [&str; 2] = [
    "26e8958fc2b227b045c3f489f2ef98f0d5dfac05d3c63339b13802886d53fc05",
    "c7176a703d4dd84fba3c0b760d10670f2a2053fa2c39ccc64ec7fd7792ac037a",
];

fn eighths() -> [[u8; 32]; 2] {
    EIGHTH.map(|text| {
        let mut bytes = [0; 32];
        assert_eq!(thin_rust_hex::decode_to_slice(text, &mut bytes), Ok(32));
        bytes
    })
}

/// The encodings of the eight points, and the other six strings that stand for
/// one of them.
fn small_order() -> (Vec<[u8; 32]>, Vec<[u8; 32]>) {
    let [first, second] = eighths();
    let canonical = vec![
        y(1),
        minus_one(),
        y(0),
        negative(y(0)),
        first,
        negative(first),
        second,
        negative(second),
    ];
    let other = vec![
        negative(y(1)),
        negative(minus_one()),
        p_plus(0),
        negative(p_plus(0)),
        p_plus(1),
        negative(p_plus(1)),
    ];
    (canonical, other)
}

/// The least `y` from 2 for which there is no `x`.
fn off_the_curve() -> [u8; 32] {
    let found = (2..32)
        .map(y)
        .find(|bytes| VerifyingKey::from_bytes(bytes).is_err());
    assert!(found.is_some(), "half of all y have no x");
    found.unwrap_or_default()
}

fn both(key: &[u8; 32], signature: &Signature) -> (Option<Refusal>, Option<Encoded>) {
    let parts = [&MESSAGE[..3], &MESSAGE[3..]];
    let strict = VerifyingKey::from_bytes(key)
        .and_then(|key| {
            let strict = key.verify_strict(MESSAGE, signature);
            assert_eq!(key.verify(MESSAGE, signature), strict);
            assert_eq!(key.prepare().verify_strict_parts(&parts, signature), strict);
            strict
        })
        .err();
    let encoded = VerifyingKey::verify_encoded_strict(key, MESSAGE, signature).err();
    assert_eq!(
        VerifyingKey::verify_encoded_strict_parts(key, &parts, signature).err(),
        encoded
    );
    (strict, encoded)
}

#[test]
fn a_scalar_is_refused_from_the_group_order_on() {
    let signing = SigningKey::from_bytes(&[1; 32]);
    let key = signing.verifying_key().to_bytes();
    let good = signing.sign(MESSAGE);
    let with = |s| Signature::from_components(*good.r_bytes(), s);

    let mut below = order();
    below[0] -= 1;
    let mismatch = (Some(Refusal::Mismatch), Some(Encoded::EquationFailed));
    assert_eq!(both(&key, &with(below)), mismatch);
    assert_eq!(both(&key, &with([0; 32])), mismatch);

    // The same residue in its next form.
    let mut carry = 0;
    let mut second = [0; 32];
    for (i, byte) in second.iter_mut().enumerate() {
        let sum = u16::from(good.s_bytes()[i]) + u16::from(order()[i]) + carry;
        *byte = sum.to_le_bytes()[0];
        carry = sum >> 8;
    }
    let mut high_bit = *good.s_bytes();
    high_bit[31] |= 0x80;
    for s in [order(), second, high_bit, [0xff; 32]] {
        let refused = (
            Some(Refusal::NonCanonicalS),
            Some(Encoded::NonCanonicalScalar),
        );
        assert_eq!(both(&key, &with(s)), refused);
        // It comes before every other check.
        let bad = Signature::from_components(p_plus(2), s);
        assert_eq!(both(&key, &bad), refused);
        assert_eq!(both(&y(1), &bad), refused);
    }
}

#[test]
fn a_key_is_refused_unless_it_encodes_a_point() {
    let signature = SigningKey::from_bytes(&[1; 32]).sign(MESSAGE);
    let (points, strings) = small_order();
    for bytes in points {
        let key = VerifyingKey::from_bytes(&bytes).expect("a point of small order is a point");
        assert!(key.is_weak());
        assert_eq!(key.to_bytes(), bytes);
        let refused = (Some(Refusal::SmallOrder), Some(Encoded::SmallOrderKey));
        assert_eq!(both(&bytes, &signature), refused);
    }
    assert_eq!(strings.len(), 6);
    for bytes in strings {
        let read = VerifyingKey::from_bytes(&bytes);
        assert_eq!(read, Err(Refusal::InvalidPublicKey));
        let refused = (
            Some(Refusal::InvalidPublicKey),
            Some(Encoded::SmallOrderKey),
        );
        assert_eq!(both(&bytes, &signature), refused);
    }
    // y from p + 2 to 2^255 − 1, and y without x.
    let above = (2..=18).flat_map(|more| [p_plus(more), negative(p_plus(more))]);
    for bytes in above.chain([off_the_curve(), negative(off_the_curve())]) {
        let refused = (
            Some(Refusal::InvalidPublicKey),
            Some(Encoded::EquationFailed),
        );
        assert_eq!(both(&bytes, &signature), refused);
    }
    assert!(!SigningKey::from_bytes(&[1; 32]).verifying_key().is_weak());
}

#[test]
fn a_nonce_point_is_refused_unless_it_encodes_a_point_of_large_order() {
    let signing = SigningKey::from_bytes(&[1; 32]);
    let key = signing.verifying_key().to_bytes();
    let s = *signing.sign(MESSAGE).s_bytes();
    let (points, strings) = small_order();
    let weak = y(0);
    for r in points {
        let signature = Signature::from_components(r, s);
        let refused = (Some(Refusal::SmallOrder), Some(Encoded::SmallOrderNonce));
        assert_eq!(both(&key, &signature), refused);
        // The key comes first where both have small order.
        let refused = (Some(Refusal::SmallOrder), Some(Encoded::SmallOrderKey));
        assert_eq!(both(&weak, &signature), refused);
    }
    for r in strings {
        let signature = Signature::from_components(r, s);
        let refused = (Some(Refusal::InvalidR), Some(Encoded::SmallOrderNonce));
        assert_eq!(both(&key, &signature), refused);
    }
    for r in [p_plus(2), negative(p_plus(18)), off_the_curve()] {
        let signature = Signature::from_components(r, s);
        let refused = (Some(Refusal::InvalidR), Some(Encoded::EquationFailed));
        assert_eq!(both(&key, &signature), refused);
        // The encoding of R is judged before the order of the key.
        let refused = (Some(Refusal::InvalidR), Some(Encoded::SmallOrderKey));
        assert_eq!(both(&weak, &signature), refused);
    }
}

#[test]
fn a_slice_of_another_length_is_refused() {
    for actual in [0, 31, 33, 63, 65] {
        let bytes = vec![0; actual];
        let refused = |expected| Refusal::InvalidLength { expected, actual };
        let key = VerifyingKey::try_from(&*bytes).err();
        assert_eq!(key, Some(refused(PUBLIC_KEY_LENGTH)));
        let signature = Signature::try_from(&*bytes).err();
        assert_eq!(signature, Some(refused(SIGNATURE_LENGTH)));
    }
    let invalid = VerifyingKey::try_from(&off_the_curve()[..]).err();
    assert_eq!(invalid, Some(Refusal::InvalidPublicKey));
}

#[test]
fn each_refusal_has_its_own_code_and_text() {
    let length = Refusal::InvalidLength {
        expected: 32,
        actual: 31,
    };
    let refusals = [
        (Refusal::InvalidPublicKey, "ed25519-invalid-public-key"),
        (Refusal::InvalidR, "ed25519-invalid-r"),
        (Refusal::NonCanonicalS, "ed25519-non-canonical-s"),
        (Refusal::SmallOrder, "ed25519-small-order"),
        (Refusal::Mismatch, "ed25519-mismatch"),
        (length, "ed25519-invalid-length"),
    ];
    let encoded = [
        (
            Encoded::NonCanonicalScalar,
            "ed25519-encoded-non-canonical-scalar",
        ),
        (Encoded::SmallOrderKey, "ed25519-encoded-small-order-key"),
        (
            Encoded::SmallOrderNonce,
            "ed25519-encoded-small-order-nonce",
        ),
        (Encoded::EquationFailed, "ed25519-encoded-equation-failed"),
    ];
    let mut texts = HashSet::new();
    for (error, code) in &refusals {
        assert_eq!(Capture::read(error).code, *code);
        assert!(texts.insert(error.to_string()));
    }
    for (error, code) in &encoded {
        assert_eq!(Capture::read(error).code, *code);
        assert!(texts.insert(error.to_string()));
    }
    assert_eq!(length.to_string(), "expected 32 bytes and found 31");
    let fields = Capture::read(&length);
    let expected = fields.field("expected");
    assert!(matches!(expected, ErrorValue::ByteCount(32)));
    assert!(matches!(fields.field("actual"), ErrorValue::ByteCount(31)));
}

/// RFC 7748, section 6.1. These are 0, 1 and −1 with their second forms. A unit
/// test takes the coordinate of every point of small order.
#[test]
fn x25519_gives_zeros_for_a_coordinate_of_small_order() {
    for coordinate in [y(0), y(1), minus_one(), p_plus(0), p_plus(1)] {
        for coordinate in [coordinate, negative(coordinate)] {
            assert_eq!(x25519(&[0x55; SECRET_KEY_LENGTH], &coordinate), [0; 32]);
        }
    }
}
