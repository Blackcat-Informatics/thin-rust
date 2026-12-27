// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Properties over generated keys and messages.

#![forbid(unsafe_code)]

use thin_rust_ed25519::{Signature, SigningKey, VerifyingKey, x25519};
use thin_rust_testkit::rng::SplitMix64;

fn bytes32(stream: &mut SplitMix64) -> [u8; 32] {
    let mut bytes = [0; 32];
    for part in bytes.as_chunks_mut::<8>().0 {
        part.copy_from_slice(&stream.next_u64().to_le_bytes());
    }
    bytes
}

/// The two forms of verification agree on every input.
fn holds(key: &[u8; 32], message: &[u8], signature: &Signature) -> bool {
    let strict = VerifyingKey::from_bytes(key)
        .and_then(|key| key.verify_strict(message, signature))
        .is_ok();
    let encoded = VerifyingKey::verify_encoded_strict(key, message, signature).is_ok();
    assert_eq!(strict, encoded);
    strict
}

#[test]
fn a_signature_holds_and_no_changed_bit_does() {
    let mut stream = SplitMix64::new(0x25);
    for round in 0..12 {
        let key = SigningKey::from_bytes(&bytes32(&mut stream));
        let public = key.verifying_key().to_bytes();
        let mut message: Vec<u8> = (0..=u8::MAX).cycle().skip(round).take(round * 13).collect();
        let signature = key.sign(&message);
        assert_eq!(signature, key.sign(&message));
        assert!(holds(&public, &message, &signature));
        assert_eq!(Signature::from_bytes(&signature.to_bytes()), signature);

        // Each round takes other bits, and together they reach every byte.
        for bit in (round..512).step_by(12) {
            let mut bytes = signature.to_bytes();
            bytes[bit / 8] ^= 1 << (bit % 8);
            assert!(!holds(&public, &message, &Signature::from_bytes(&bytes)));
        }
        for bit in (round..256).step_by(12) {
            let mut other = public;
            other[bit / 8] ^= 1 << (bit % 8);
            assert!(!holds(&other, &message, &signature));
        }
        message.push(0);
        assert!(!holds(&public, &message, &signature));
        message.pop();
        for bit in (0..message.len() * 8).step_by(29) {
            message[bit / 8] ^= 1 << (bit % 8);
            assert!(!holds(&public, &message, &signature));
            message[bit / 8] ^= 1 << (bit % 8);
        }
    }
}

/// The table of the base point and the ladder give the same multiple: the first
/// serves the coordinate 9 and the second `9 + p`, which is the same element.
#[test]
fn the_two_ways_of_x25519_agree() {
    let mut nine = [0; 32];
    nine[0] = 9;
    let mut second = [0xff; 32];
    second[0] = 0xed + 9;
    second[31] = 0x7f;
    let mut stream = SplitMix64::new(0x7748);
    for _ in 0..40 {
        let scalar = bytes32(&mut stream);
        let public = x25519(&scalar, &nine);
        assert_eq!(public, x25519(&scalar, &second));
        // The top bit of a coordinate does not count.
        nine[31] ^= 0x80;
        assert_eq!(public, x25519(&scalar, &nine));

        let other = bytes32(&mut stream);
        let shared = x25519(&other, &public);
        assert_eq!(shared, x25519(&scalar, &x25519(&other, &nine)));
    }
}

#[test]
fn debug_shows_a_public_key_and_no_secret() {
    let key = SigningKey::from_bytes(&[0xa5; 32]);
    let public = VerifyingKey::from(&key);
    let shown = format!("{public:?}");
    let digits = thin_rust_hex::Lower(public.as_bytes());
    assert_eq!(shown, format!("VerifyingKey({digits})"));
    assert_eq!(
        format!("{key:?}"),
        format!("SigningKey {{ public: {shown}, .. }}")
    );
    assert_eq!(key.to_bytes(), [0xa5; 32]);

    let signature = Signature::from_components([0xab; 32], [0x0c; 32]);
    let expected = format!("Signature({}{})", "ab".repeat(32), "0c".repeat(32));
    assert_eq!(format!("{signature:?}"), expected);
}
