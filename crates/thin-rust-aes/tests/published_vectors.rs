// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The published vectors of both modes, on every backend of this processor.

#![forbid(unsafe_code)]

mod vectors;

use thin_rust_aes::{Aes256Gcm, Aes256GcmSiv, Backend, Error};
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
