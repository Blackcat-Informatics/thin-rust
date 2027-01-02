// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! No operation allocates, whether it succeeds or refuses.

#![forbid(unsafe_code)]

use std::hint::black_box;

use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow, Measurement};
use thin_rust_ecdsa::{KeyError, VerifyError, p256, p384, p521, secp256k1};

#[path = "support/openssl.rs"]
mod openssl;

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

macro_rules! run {
    ($curve:ident) => {{
        let key = $curve::SigningKey::from_bytes(&black_box([7; 32])).unwrap();
        let public = key.verifying_key();
        let signature = key.sign(black_box(&[3; 300]));
        assert_eq!(public.verify(&[3; 300], &signature), Ok(()));
        assert_eq!(public.verify_any_s(&[3; 300], &signature), Ok(()));
        assert_eq!(public.verify(&[4], &signature), Err(VerifyError::Mismatch));
        assert_eq!(
            $curve::VerifyingKey::from_bytes(&public.to_bytes()),
            Ok(public)
        );
        assert_eq!(
            $curve::VerifyingKey::from_bytes(&[2; 4]).map(|_| ()),
            Err(KeyError::InvalidLength {
                expected: 33,
                actual: 4
            })
        );
    }};
}

macro_rules! verify {
    ($curve:ident, $width:literal, $key:expr, $signature:expr) => {{
        let key = $curve::VerifyingKey::from_uncompressed(black_box($key)).unwrap();
        let signature = $curve::Signature::from_der(black_box($signature)).unwrap();
        assert_eq!(key.verify(b"a message", &signature), Ok(()));
        assert_eq!(
            key.verify(&[4], &$curve::Signature::from_bytes(&signature.to_bytes())),
            Err(VerifyError::Mismatch)
        );
        assert_eq!(
            $curve::VerifyingKey::from_uncompressed(&key.to_uncompressed()),
            Ok(key)
        );
        assert_eq!(
            $curve::VerifyingKey::from_uncompressed(&[4; 4]).map(|_| ()),
            Err(KeyError::InvalidLength {
                expected: 1 + 2 * $width,
                actual: 4
            })
        );
        assert_eq!(
            $curve::Signature::from_der(&[0x30]),
            Err(VerifyError::InvalidEncoding)
        );
    }};
}

#[test]
fn every_operation_allocates_nothing() {
    let decode = |text| thin_rust_hex::decode(text).unwrap();
    let p384 = (decode(openssl::P384_KEY), decode(openssl::P384_SIGNATURE));
    let p521 = (decode(openssl::P521_KEY), decode(openssl::P521_SIGNATURE));
    let window = CurrentThreadWindow::open();
    {
        run!(p256);
        run!(secp256k1);
        verify!(p384, 48, &p384.0, &p384.1);
        verify!(p521, 66, &p521.0, &p521.1);
    }
    assert_eq!(window.close(), Measurement::default());
}
