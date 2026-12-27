// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! No operation allocates, whether it succeeds or refuses.

#![forbid(unsafe_code)]

use std::hint::black_box;

use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow, Measurement};
use thin_rust_ed25519::{Signature, SigningKey, VerifyingKey, x25519};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

#[test]
fn every_operation_allocates_nothing() {
    let message = [7; 300];
    let window = CurrentThreadWindow::open();
    {
        let key = SigningKey::from_bytes(black_box(&[1; 32]));
        let again = SigningKey::from_bytes(key.as_bytes());
        assert_eq!(key.to_bytes(), again.to_bytes());
        let signature = key.sign(black_box(&message));

        let public = VerifyingKey::from(&key);
        assert_eq!(VerifyingKey::from_bytes(public.as_bytes()), Ok(public));
        assert_eq!(VerifyingKey::try_from(&public.to_bytes()[..]), Ok(public));
        assert!(!public.is_weak());

        let copy = Signature::from_bytes(&signature.to_bytes());
        let parts = Signature::from_components(*copy.r_bytes(), *copy.s_bytes());
        assert_eq!(Signature::try_from(&parts.to_bytes()[..]), Ok(signature));

        for (message, holds) in [(&message[..], true), (&message[1..], false)] {
            assert_eq!(public.verify_strict(message, &signature).is_ok(), holds);
            assert_eq!(public.verify(message, &signature).is_ok(), holds);
            let encoded =
                VerifyingKey::verify_encoded_strict(public.as_bytes(), message, &signature);
            assert_eq!(encoded.is_ok(), holds);
        }
        assert!(VerifyingKey::from_bytes(&[0xff; 32]).is_err());
        assert!(VerifyingKey::try_from(&message[..]).is_err());
        assert!(Signature::try_from(&message[..]).is_err());

        let mut base = [0; 32];
        base[0] = 9;
        let shared = x25519(&[2; 32], &x25519(&[3; 32], &base));
        black_box(shared);
    }
    assert_eq!(window.close(), Measurement::default());
}
