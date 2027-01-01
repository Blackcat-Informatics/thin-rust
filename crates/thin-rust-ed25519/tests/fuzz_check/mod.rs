// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! What holds for the reader of Ed25519 keys and signatures on any bytes. The fuzz
//! target and the corpus test both call it.

use thin_rust_ed25519::{EncodedVerificationError, Signature, SigningKey, VerifyingKey};

/// The order of the group, as its upper and its lower half.
pub const ORDER: (u128, u128) = (1 << 124, 0x14de_f9de_a2f7_9cd6_5812_631a_5cf5_d3ed);

/// The upper and the lower half of `S`.
fn scalar(signature: &[u8; 64]) -> (u128, u128) {
    let (halves, _) = signature.as_chunks::<16>();
    (
        u128::from_le_bytes(halves[3]),
        u128::from_le_bytes(halves[2]),
    )
}

/// Whether the signature is accepted. The three forms of the one rule agree, a refusal
/// is the same when it is repeated, and `S` is refused for its range exactly where it is
/// not below the order.
fn accepted(encoded: &[u8; 32], message: &[u8], signature: &Signature) -> bool {
    let whole = VerifyingKey::verify_encoded_strict(encoded, message, signature);
    assert_eq!(
        whole == Err(EncodedVerificationError::NonCanonicalScalar),
        scalar(&signature.to_bytes()) >= ORDER
    );
    let whole = whole.is_ok();
    let Ok(key) = VerifyingKey::from_bytes(encoded) else {
        assert!(!whole, "a refused key verified a signature");
        return false;
    };
    assert_eq!(key.to_bytes(), *encoded);
    let strict = key.verify_strict(message, signature);
    assert_eq!(key.verify_strict(message, signature), strict);
    assert_eq!(key.verify(message, signature), strict);
    assert_eq!(whole, strict.is_ok());
    whole
}

/// Reads a key, a signature, the place and the value of a change, and a message.
///
/// A key and a signature from any bytes have one outcome in every form of the rule. An
/// accepted key is written as it was read. A signature that the crate makes is accepted.
/// It is refused once one of its bytes, or the message, is changed, and with the order
/// added to `S`.
///
/// # Panics
///
/// Panics when one of these does not hold.
pub fn check(data: &[u8]) {
    let Some((encoded, rest)) = data.split_first_chunk::<32>() else {
        return;
    };
    let Some((bytes, rest)) = rest.split_first_chunk::<64>() else {
        return;
    };
    let [at, change, message @ ..] = rest else {
        return;
    };

    let signature = Signature::from_bytes(bytes);
    assert_eq!(signature.to_bytes(), *bytes);
    accepted(encoded, message, &signature);

    let secret = SigningKey::from_bytes(encoded);
    let public = secret.verifying_key().to_bytes();
    let mut made = secret.sign(message).to_bytes();
    let signature = Signature::from_bytes(&made);
    assert!(accepted(&public, message, &signature));

    // The equation holds for `S` plus the order too, so its range alone refuses it.
    let (upper, lower) = scalar(&made);
    let (lower, carry) = lower.overflowing_add(ORDER.1);
    let upper = upper + ORDER.0 + u128::from(carry);
    let mut twin = made;
    twin[32..48].copy_from_slice(&lower.to_le_bytes());
    twin[48..].copy_from_slice(&upper.to_le_bytes());
    assert!(!accepted(&public, message, &Signature::from_bytes(&twin)));

    if *change != 0 {
        let other = [message, &[*change]].concat();
        assert!(!accepted(&public, &other, &signature));
        made[usize::from(*at) % 64] ^= change;
        let altered = Signature::from_bytes(&made);
        assert!(!accepted(&public, message, &altered));
    }
}
