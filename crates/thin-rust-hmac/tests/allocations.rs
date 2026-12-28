// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! No operation allocates, whether it succeeds or refuses.

#![forbid(unsafe_code)]

use std::hint::black_box;

use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow, Measurement};
use thin_rust_hmac::{Hmac, Pbkdf2Error, hmac, pbkdf2};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

#[test]
fn every_operation_allocates_nothing() {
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
        }
    }
    assert_eq!(window.close(), Measurement::default());
}
