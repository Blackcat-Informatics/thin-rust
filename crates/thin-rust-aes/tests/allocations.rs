// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! No operation allocates, whether it succeeds or refuses.

#![forbid(unsafe_code)]

use std::hint::black_box;

use thin_rust_aes::{Aes256Gcm, Aes256GcmSiv, Backend, Error};
use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow, Measurement};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

/// Every public operation on whole passes and on a rest.
macro_rules! check {
    ($cipher:ident) => {
        let window = CurrentThreadWindow::open();
        {
            let key = black_box([1; 32]);
            let portable = $cipher::with_backend(&key, Backend::Portable);
            for cipher in portable.into_iter().chain([$cipher::new(&key)]) {
                let mut buffer = black_box([7; 1000]);
                let sealed = cipher.encrypt_in_place_detached(&[2; 12], &[3; 300], &mut buffer);
                let tag = sealed.unwrap_or_default();
                let opened =
                    cipher.decrypt_in_place_detached(&[2; 12], &[3; 300], &mut buffer, &tag);
                assert_eq!((opened, buffer), (Ok(()), [7; 1000]));
                let refused = cipher.decrypt_in_place_detached(&[2; 12], &[], &mut buffer, &tag);
                assert_eq!(refused, Err(Error::Authentication));
            }
        }
        assert_eq!(window.close(), Measurement::default());
    };
}

#[test]
fn every_operation_allocates_nothing() {
    check!(Aes256Gcm);
    check!(Aes256GcmSiv);
}
