// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Authenticate messages in both AEAD modes and exchange an unpadded CBC record.

#![forbid(unsafe_code)]

use thin_rust_aes::{Aes256Cbc, Aes256Gcm, Aes256GcmSiv, Backend, Error};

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
    // CTAP 2.1 PIN/UV protocol 2 carries the IV before the unpadded
    // ciphertext. A host supplies fresh random bytes and authenticates
    // the fields required by its protocol separately.
    let cbc = Aes256Cbc::new(&core::array::from_fn(|i| i.to_le_bytes()[0]));
    let mut wire = [7; 48];
    let Some((iv, text)) = wire.split_first_chunk_mut::<16>() else {
        return Err(Error::Length);
    };
    *iv = 0x1011_1213_1415_1617_1819_1a1b_1c1d_1e1f_u128.to_be_bytes();
    assert_eq!(cbc.encrypt_in_place(iv, text), Ok(()));
    assert_eq!(
        text[..16],
        0x057c_187e_c833_d2dc_aa3d_7eea_8ab4_c591_u128.to_be_bytes()
    );
    assert_eq!(
        text[16..],
        0xd0d5_8e34_87e2_1fde_a99c_0e53_3cb8_d9eb_u128.to_be_bytes()
    );
    assert!(cbc.decrypt_in_place(iv, &mut text[1..]).is_err());
    assert_eq!(cbc.decrypt_in_place(iv, text), Ok(()));
    assert_eq!(text, [7; 32]);
    Ok(())
}
