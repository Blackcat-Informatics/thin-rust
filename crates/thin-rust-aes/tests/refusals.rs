// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! A message that differs in one bit is refused, and its buffer is cleared.

#![forbid(unsafe_code)]

use thin_rust_aes::{Aes256Gcm, Aes256GcmSiv, Backend, BackendUnavailable, Error};

/// Changes each byte of the tag, and the bytes of the text and the associated data
/// at the start, at the end and behind each whole block.
macro_rules! check {
    ($cipher:ident, $backend:expr) => {
        let key = [3; 32];
        let nonce = [5; 12];
        let cipher = $cipher::with_backend(&key, $backend).unwrap();
        let aad = [7; 35];
        let mut sealed = [9; 300];
        let tag = cipher
            .encrypt_in_place_detached(&nonce, &aad, &mut sealed)
            .unwrap();
        let refused = |nonce: [u8; 12], aad: &[u8], mut buffer: [u8; 300], tag: [u8; 16]| {
            let opened = cipher.decrypt_in_place_detached(&nonce, aad, &mut buffer, &tag);
            assert_eq!(opened, Err(Error::Authentication));
            assert_eq!(buffer, [0; 300]);
        };
        for at in 0..16 {
            let mut other = tag;
            other[at] ^= 1 << (at % 8);
            refused(nonce, &aad, sealed, other);
        }
        for at in (0..300).step_by(16).chain([299]) {
            let mut other = sealed;
            other[at] ^= 0x80;
            refused(nonce, &aad, other, tag);
        }
        for at in [0, 16, 32, 34] {
            let mut other = aad;
            other[at] ^= 1;
            refused(nonce, &other, sealed, tag);
        }
        refused(nonce, &aad[..34], sealed, tag);
        refused([4; 12], &aad, sealed, tag);
        let opened = cipher.decrypt_in_place_detached(&nonce, &aad, &mut sealed, &tag);
        assert_eq!((opened, sealed), (Ok(()), [9; 300]));
    };
}

#[test]
fn a_changed_message_is_refused_and_its_buffer_cleared() {
    let selected = [Backend::X86Vaes, Backend::X86Aesni, Backend::Aarch64Aes]
        .into_iter()
        .filter(|&backend| Aes256Gcm::with_backend(&[0; 32], backend).is_ok());
    for backend in selected.chain([Backend::Portable]) {
        check!(Aes256Gcm, backend);
        check!(Aes256GcmSiv, backend);
    }
}

/// A backend of another processor family is refused.
#[test]
fn a_backend_of_another_target_is_refused() {
    let foreign = if cfg!(target_arch = "aarch64") {
        Backend::X86Aesni
    } else {
        Backend::Aarch64Aes
    };
    let gcm = Aes256Gcm::with_backend(&[0; 32], foreign);
    assert_eq!(gcm.err(), Some(BackendUnavailable));
    let siv = Aes256GcmSiv::with_backend(&[0; 32], foreign);
    assert_eq!(siv.err(), Some(BackendUnavailable));
}
