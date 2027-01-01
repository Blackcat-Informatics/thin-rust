// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! What holds for the reader of Ed25519 keys and signatures on any bytes. The fuzz
//! target and the corpus test both call it.

use thin_rust_ed25519::{Signature, SigningKey, VerifyingKey};

/// Whether the signature is accepted. The three forms of the one rule agree, and a
/// refusal is the same when it is repeated.
fn accepted(encoded: &[u8; 32], message: &[u8], signature: &Signature) -> bool {
    let whole = VerifyingKey::verify_encoded_strict(encoded, message, signature).is_ok();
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
/// accepted key is written as it was read. A signature that the crate makes is accepted,
/// and is refused once one of its bytes, or the message, is changed.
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
    if *change != 0 {
        let other = [message, &[*change]].concat();
        assert!(!accepted(&public, &other, &signature));
        made[usize::from(*at) % 64] ^= change;
        let altered = Signature::from_bytes(&made);
        assert!(!accepted(&public, message, &altered));
    }
}
