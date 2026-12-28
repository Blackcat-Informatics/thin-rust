// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The published vectors of the three modes, on every backend of this processor.

#![forbid(unsafe_code)]

mod vectors;

use thin_rust_aes::{Aes256Cbc, Aes256Gcm, Aes256GcmSiv, Backend, Error};
use thin_rust_testkit::vectors::{EMPTY_FIELD, VectorFile};
use vectors::cavp::CAVP;
use vectors::rfc8452::RFC_8452;

const BACKENDS: [Backend; 4] = [
    Backend::Portable,
    Backend::X86Aesni,
    Backend::X86Vaes,
    Backend::Aarch64Aes,
];

fn hex(field: &str) -> Vec<u8> {
    let field = if field == EMPTY_FIELD { "" } else { field };
    let mut bytes = vec![0; field.len() / 2];
    let decoded = thin_rust_hex::decode_to_slice(field, &mut bytes);
    assert_eq!(decoded, Ok(field.len() / 2));
    bytes
}

fn array<const N: usize>(field: &str) -> [u8; N] {
    let mut bytes = [0; N];
    bytes.copy_from_slice(&hex(field));
    bytes
}

/// Runs every record of a file on every key that `$cipher` makes.
macro_rules! check {
    ($cipher:ident, $file:expr, $count:expr) => {
        let file = VectorFile::load($file);
        assert_eq!(file.records().len(), $count);
        for record in file.records() {
            let line = record.line;
            let fields: Vec<&str> = record.fields.iter().map(AsRef::as_ref).collect();
            let [kind, key, nonce, aad, plaintext, ciphertext, tag] = fields[..] else {
                panic!("line {line}: no form of a record");
            };
            let (key, nonce, tag) = (array(key), array(nonce), array(tag));
            let (aad, plaintext, ciphertext) = (hex(aad), hex(plaintext), hex(ciphertext));
            let named = BACKENDS
                .into_iter()
                .filter_map(|backend| $cipher::with_backend(&key, backend).ok());
            for cipher in named.chain([$cipher::new(&key)]) {
                if kind == "seal" {
                    let mut buffer = plaintext.clone();
                    let sealed = cipher.encrypt_in_place_detached(&nonce, &aad, &mut buffer);
                    assert_eq!((sealed, &buffer), (Ok(tag), &ciphertext), "line {line}");
                }
                let mut buffer = ciphertext.clone();
                let opened = cipher.decrypt_in_place_detached(&nonce, &aad, &mut buffer, &tag);
                if kind == "refuse" {
                    let zeros = vec![0; buffer.len()];
                    let refused = (Err(Error::Authentication), zeros);
                    assert_eq!((opened, buffer), refused, "line {line}");
                } else {
                    assert_eq!((opened, &buffer), (Ok(()), &plaintext), "line {line}");
                }
            }
        }
    };
}

#[test]
fn the_validation_vectors_of_gcm_hold() {
    check!(Aes256Gcm, CAVP, 100);
}

#[test]
fn the_vectors_of_rfc_8452_hold() {
    check!(Aes256GcmSiv, RFC_8452, 26);
}

/// NIST SP 800-38A F.2.5 and F.2.6. Each prefix is also a complete CBC
/// message. A separate call can continue from the preceding ciphertext.
#[test]
fn cbc_matches_the_standard_in_both_directions() {
    let key = array("603deb1015ca71be2b73aef0857d77811f352c073b6108d72d9810a30914dff4");
    let iv = array("000102030405060708090a0b0c0d0e0f");
    let plain = hex(concat!(
        "6bc1bee22e409f96e93d7e117393172a",
        "ae2d8a571e03ac9c9eb76fac45af8e51",
        "30c81c46a35ce411e5fbc1191a0a52ef",
        "f69f2445df4f9b17ad2b417be66c3710"
    ));
    let expected = hex(concat!(
        "f58c4c04d6e5f1ba779eabfb5f7bfbd6",
        "9cfc4e967edb808d679f777bc6702c7d",
        "39f23369a9d9bacfa530e26304231461",
        "b2eb05e2c39be9fcda6c19078c6a9d1b"
    ));
    for cipher in BACKENDS
        .into_iter()
        .filter_map(|b| Aes256Cbc::with_backend(&key, b).ok())
        .chain([Aes256Cbc::new(&key)])
    {
        let mut data = plain.clone();
        cipher.encrypt_in_place(&iv, &mut data).unwrap();
        assert_eq!(data, expected);
        cipher.decrypt_in_place(&iv, &mut data).unwrap();
        assert_eq!(data, plain);
        let (first, rest) = data.split_first_chunk_mut::<16>().unwrap();
        cipher.encrypt_in_place(&iv, first).unwrap();
        cipher.encrypt_in_place(first, rest).unwrap();
        assert_eq!(data, expected);
    }
}

/// A fresh key and a reusable key must agree for partial blocks of both
/// inputs, including when the hash crosses the next group of powers.
#[test]
fn single_message_gcm_matches_reusable_gcm() {
    let mut rng = thin_rust_testkit::rng::SplitMix64::new(0x4743_4d01);
    let key = core::array::from_fn(|_| rng.next_u64().to_le_bytes()[0]);
    let cipher = Aes256Gcm::with_backend(&key, Backend::Portable).unwrap();
    for (aad, len) in [
        (0, 0),
        (0, 1),
        (15, 16),
        (16, 17),
        (17, 17),
        (31, 81),
        (32, 111),
        (33, 256),
    ] {
        let nonce = core::array::from_fn(|_| rng.next_u64().to_le_bytes()[0]);
        let aad = &[1; 33][..aad];
        let mut text = vec![5; len];
        let mut expected = text.clone();
        let tag = cipher
            .encrypt_in_place_detached(&nonce, aad, &mut expected)
            .unwrap();
        let own = Aes256Gcm::encrypt_once_detached(&key, &nonce, aad, &mut text).unwrap();
        assert_eq!((&text, own), (&expected, tag));
        Aes256Gcm::decrypt_once_detached(&key, &nonce, aad, &mut text, &tag).unwrap();
        assert_eq!(text, vec![5; len]);
        let mut wrong = nonce;
        wrong[0] ^= 1;
        let refused = Aes256Gcm::decrypt_once_detached(&key, &wrong, aad, &mut expected, &tag);
        assert_eq!(refused, Err(Error::Authentication));
        assert_eq!(expected, vec![0; len]);
    }
}
