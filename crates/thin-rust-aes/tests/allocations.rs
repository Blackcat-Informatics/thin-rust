// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! No operation allocates, whether it succeeds or refuses.

#![forbid(unsafe_code)]

use std::hint::black_box;

use thin_rust_aes::{Aes256Cbc, Aes256Gcm, Aes256GcmSiv, Backend, Error};
use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow, Measurement};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

/// Every public operation on whole passes and on a rest.
macro_rules! check {
    ($cipher:ident) => {
        let mut rng = thin_rust_testkit::rng::SplitMix64::new(0x0102_0304);
        let nonce = core::array::from_fn(|_| rng.next_u64().to_le_bytes()[0]);
        let window = CurrentThreadWindow::open();
        {
            let key = black_box([1; 32]);
            let portable = $cipher::with_backend(&key, Backend::Portable);
            for cipher in portable.into_iter().chain([$cipher::new(&key)]) {
                let mut buffer = black_box([7; 1000]);
                let sealed = cipher.encrypt_in_place_detached(&nonce, &[3; 300], &mut buffer);
                let tag = sealed.unwrap_or_default();
                let opened = cipher.decrypt_in_place_detached(&nonce, &[3; 300], &mut buffer, &tag);
                assert_eq!((opened, buffer), (Ok(()), [7; 1000]));
                let mut joined = [7; 1016];
                cipher
                    .encrypt_in_place(&nonce, &[3; 300], &mut joined)
                    .unwrap();
                assert_eq!(joined[1000..], tag);
                let plain = cipher
                    .decrypt_in_place(&nonce, &[3; 300], &mut joined)
                    .unwrap();
                assert_eq!(plain, &[7; 1000]);
                let refused = cipher.decrypt_in_place_detached(&nonce, &[], &mut buffer, &tag);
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
    let mut rng = thin_rust_testkit::rng::SplitMix64::new(0x616c_6c6f);
    let nonce = core::array::from_fn(|_| rng.next_u64().to_le_bytes()[0]);
    let iv = core::array::from_fn(|_| rng.next_u64().to_le_bytes()[0]);
    let window = CurrentThreadWindow::open();
    let key = black_box([9; 32]);
    let mut bytes = black_box([4; 32]);
    let tag = Aes256Gcm::encrypt_once_detached(&key, &nonce, &[], &mut bytes).unwrap();
    Aes256Gcm::decrypt_once_detached(&key, &nonce, &[], &mut bytes, &tag).unwrap();
    assert_eq!(bytes, [4; 32]);
    for cipher in [
        Backend::Portable,
        Backend::X86Aesni,
        Backend::X86Vaes,
        Backend::Aarch64Aes,
    ]
    .into_iter()
    .filter_map(|b| Aes256Cbc::with_backend(&key, b).ok())
    .chain([Aes256Cbc::new(&key)])
    {
        let mut buffer = black_box([1; 529]);
        cipher.encrypt_in_place(&iv, &mut buffer[1..]).unwrap();
        cipher.decrypt_in_place(&iv, &mut buffer[1..]).unwrap();
        assert_eq!(buffer, [1; 529]);
        assert!(cipher.encrypt_in_place(&iv, &mut buffer).is_err());
        assert!(cipher.decrypt_in_place(&iv, &mut buffer).is_err());
    }
    assert_eq!(window.close(), Measurement::default());
}
