// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! No operation allocates, whether it succeeds or refuses.

#![forbid(unsafe_code)]

use std::hint::black_box;

use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow, Measurement};
use thin_rust_hmac::{HkdfError, Hmac, Pbkdf2Error, hkdf, hkdf_expand, hkdf_extract, hmac, pbkdf2};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

#[test]
fn every_operation_allocates_nothing() {
    let salt: [u8; 16] = core::array::from_fn(|index| index.to_le_bytes()[0]);
    let window = CurrentThreadWindow::open();
    {
        // A key that is padded and one that is hashed.
        for len in [32, 100] {
            let key = &black_box([1; 100])[..len];
            let mut keyed = Hmac::new(key);
            let mut state = keyed.clone();
            for part in black_box([2; 300]).chunks(70) {
                state.update(part);
            }
            assert_eq!(state.finalize_reset(), hmac(key, &[2; 300]));
            keyed.clone_from(&state);
            assert_eq!(keyed.finalize_reset(), hmac(key, &[]));
            let mut out = [0; 70];
            assert_eq!(pbkdf2(key, &[3; 16], 2, &mut out), Ok(()));
            assert_ne!(out, [0; 70]);
            let refused = pbkdf2(key, &[3; 16], 0, &mut out);
            assert_eq!(refused, Err(Pbkdf2Error::ZeroIterations));
            let mut derived = [0; 70];
            assert_eq!(hkdf(&salt, key, &[4; 9], &mut derived), Ok(()));
            let root = hkdf_extract(&salt, key);
            assert_eq!(hkdf_expand(&root, &[4; 9], &mut out), Ok(()));
            assert_eq!(out, derived);
            let refused = hkdf_expand(&root, &[], &mut black_box([0; 8161]));
            assert_eq!(refused, Err(HkdfError::OutputTooLong { length: 8161 }));
        }
    }
    assert_eq!(window.close(), Measurement::default());
}
