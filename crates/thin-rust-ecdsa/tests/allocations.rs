// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! No operation allocates, whether it succeeds or refuses.

#![forbid(unsafe_code)]

use std::hint::black_box;

use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow, Measurement};
use thin_rust_ecdsa::{KeyError, VerifyError, p256, secp256k1};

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

#[test]
fn every_operation_allocates_nothing() {
    let window = CurrentThreadWindow::open();
    {
        run!(p256);
        run!(secp256k1);
    }
    assert_eq!(window.close(), Measurement::default());
}
