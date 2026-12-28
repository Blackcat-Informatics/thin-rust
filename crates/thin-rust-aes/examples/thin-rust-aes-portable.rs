// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Seal and open a message in both modes, and see a changed one refused and cleared.

#![forbid(unsafe_code)]

use thin_rust_aes::{Aes256Gcm, Aes256GcmSiv, Backend, Error};

const TEXT: [u8; 12] = *b"pay 5 to Ada";

fn main() -> Result<(), Error> {
    // A program takes its key from a source of secret random bytes and never repeats
    // a nonce under it.
    let (key, nonce, order) = ([7; 32], [1; 12], b"order 17");

    let gcm = Aes256Gcm::new(&key);
    let mut buffer = TEXT;
    let tag = gcm.encrypt_in_place_detached(&nonce, order, &mut buffer)?;
    assert_ne!(buffer, TEXT);
    let sealed = buffer;
    gcm.decrypt_in_place_detached(&nonce, order, &mut buffer, &tag)?;
    assert_eq!(buffer, TEXT);
    buffer = sealed;
    let refused = gcm.decrypt_in_place_detached(&nonce, b"order 18", &mut buffer, &tag);
    assert_eq!((refused, buffer), (Err(Error::Authentication), [0; 12]));

    let siv = Aes256GcmSiv::new(&key);
    buffer = TEXT;
    let mut tag = siv.encrypt_in_place_detached(&nonce, order, &mut buffer)?;
    let sealed = buffer;
    siv.decrypt_in_place_detached(&nonce, order, &mut buffer, &tag)?;
    assert_eq!(buffer, TEXT);
    buffer = sealed;
    tag[0] ^= 1;
    let refused = siv.decrypt_in_place_detached(&nonce, order, &mut buffer, &tag);
    assert_eq!((refused, buffer), (Err(Error::Authentication), [0; 12]));

    // The portable form runs everywhere and gives the same bytes.
    if let Ok(portable) = Aes256Gcm::with_backend(&key, Backend::Portable) {
        let mut other = TEXT;
        let tag = portable.encrypt_in_place_detached(&nonce, order, &mut other)?;
        gcm.decrypt_in_place_detached(&nonce, order, &mut other, &tag)?;
        assert_eq!(other, TEXT);
    }
    Ok(())
}
