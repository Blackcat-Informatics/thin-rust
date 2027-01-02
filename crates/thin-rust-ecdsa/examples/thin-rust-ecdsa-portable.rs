// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Sign a message on each curve that signs, verify it with the parsed public
//! key and see a changed message and a wrong key refused. Verify a signature
//! of OpenSSL on each curve that verifies only.

#![forbid(unsafe_code)]

use thin_rust_ecdsa::{KeyError, VerifyError, p256, p384, p521, secp256k1};

#[path = "../tests/support/openssl.rs"]
mod openssl;

macro_rules! round_trip {
    ($curve:ident) => {{
        let key = $curve::SigningKey::from_bytes(&[7; 32])?;
        let signature = key.sign(b"a commit");
        let public = $curve::VerifyingKey::from_bytes(&key.verifying_key().to_bytes())?;
        assert_eq!(public.verify(b"a commit", &signature), Ok(()));
        assert_eq!(
            public.verify(b"another", &signature),
            Err(VerifyError::Mismatch)
        );
        let refused = $curve::SigningKey::from_bytes(&[0; 32]).map(|_| ());
        assert_eq!(refused, Err(KeyError::ScalarOutOfRange));
    }};
}

macro_rules! verify {
    ($curve:ident, $key:expr, $signature:expr) => {{
        let (mut key, mut signature) = ([0; 133], [0; 139]);
        let length = thin_rust_hex::decode_to_slice($key, &mut key)?;
        let key = &key[..length];
        let public = $curve::VerifyingKey::from_uncompressed(key)?;
        assert_eq!(public.to_uncompressed().as_slice(), key);
        let length = thin_rust_hex::decode_to_slice($signature, &mut signature)?;
        let signature = $curve::Signature::from_der(&signature[..length])?;
        assert_eq!(public.verify(b"a message", &signature), Ok(()));
        assert_eq!(
            public.verify(b"another", &signature),
            Err(VerifyError::Mismatch)
        );
    }};
}

fn main() -> Result<(), Box<dyn core::error::Error>> {
    round_trip!(p256);
    round_trip!(secp256k1);
    verify!(p384, openssl::P384_KEY, openssl::P384_SIGNATURE);
    verify!(p521, openssl::P521_KEY, openssl::P521_SIGNATURE);
    Ok(())
}
