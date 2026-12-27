// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Sign and verify a message, see a changed one refused, and agree on a secret.

#![forbid(unsafe_code)]

use thin_rust_ed25519::{
    EncodedVerificationError, Signature, SignatureError, SigningKey, VerifyingKey, x25519,
};

/// The public key and the start of the signature of test 1 in RFC 8032, section
/// 7.1, for an empty message.
const SECRET: &str = "9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60";
const PUBLIC: &str = "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a";
const SIGNATURE_START: [u8; 4] = [0xe5, 0x56, 0x43, 0x00];

fn main() {
    assert_eq!(run(), Ok(()));
}

fn run() -> Result<(), SignatureError> {
    let secret = thin_rust_hex::decode_32(SECRET).unwrap_or_default();
    let public = thin_rust_hex::decode_32(PUBLIC).unwrap_or_default();
    let key = SigningKey::from_bytes(&secret);
    assert_eq!(key.verifying_key().to_bytes(), public);
    assert_eq!(key.sign(b"").to_bytes()[..4], SIGNATURE_START);

    let parts: [&[u8]; 3] = [b"pay ", b"5", b" to Ada"];
    let signature = key.sign_parts(&parts);
    assert_eq!(signature.as_bytes(), key.sign(b"pay 5 to Ada").as_bytes());
    let reader = VerifyingKey::from_bytes(&public)?;
    let prepared = reader.prepare();
    prepared.verify_strict_parts(&parts, &signature)?;
    assert_eq!(reader.verify_strict(b"pay 5 to Ada", &signature), Ok(()));
    assert_eq!(
        prepared.verify_strict(b"pay 9 to Ada", &signature),
        Err(SignatureError::Mismatch)
    );

    // A signature that would hold for every message under a key of small order.
    let mut neutral = [0; 32];
    neutral[0] = 1;
    let trivial = Signature::from_components(neutral, [0; 32]);
    assert_eq!(
        VerifyingKey::verify_encoded_strict(&neutral, b"any message", &trivial),
        Err(EncodedVerificationError::SmallOrderKey)
    );

    let mut base = [0; 32];
    base[0] = 9;
    let (ada, ben) = ([1; 32], [2; 32]);
    let shared = x25519(&ada, &x25519(&ben, &base));
    assert_eq!(shared, x25519(&ben, &x25519(&ada, &base)));
    assert_ne!(shared, [0; 32]);
    Ok(())
}
