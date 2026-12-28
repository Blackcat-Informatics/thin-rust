// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! A message that differs in one bit is refused, and its buffer is cleared.

#![forbid(unsafe_code)]

use thin_rust_aes::{Aes256Cbc, Aes256Gcm, Aes256GcmSiv, Backend, BackendUnavailable, Error};

/// Changes each byte of the tag, and the bytes of the text and the associated data
/// at the start, at the end and behind each whole block.
macro_rules! check {
    ($cipher:ident, $backend:expr) => {
        let key = [3; 32];
        let mut rng = thin_rust_testkit::rng::SplitMix64::new(0x0a0b_0c0d);
        let nonce = core::array::from_fn(|_| rng.next_u64().to_le_bytes()[0]);
        let cipher = $cipher::with_backend(&key, $backend).unwrap();
        let aad = [7; 35];
        let mut sealed = [9; 300];
        let tag = cipher
            .encrypt_in_place_detached(&nonce, &aad, &mut sealed)
            .unwrap();
        let mut joined = [0; 316];
        joined[..300].copy_from_slice(&sealed);
        joined[300..].copy_from_slice(&tag);
        joined[315] ^= 1;
        assert_eq!(
            cipher.decrypt_in_place(&nonce, &aad, &mut joined),
            Err(Error::Authentication)
        );
        assert_eq!(joined, [0; 316]);
        let mut short = [1; 15];
        assert_eq!(
            cipher.encrypt_in_place(&nonce, &aad, &mut short),
            Err(Error::Length)
        );
        assert_eq!(short, [1; 15]);
        assert_eq!(
            cipher.decrypt_in_place(&nonce, &aad, &mut short),
            Err(Error::Length)
        );
        assert_eq!(short, [0; 15]);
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
        let mut wrong = nonce;
        wrong[0] ^= 1;
        refused(wrong, &aad, sealed, tag);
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
    assert_eq!(
        Aes256Cbc::with_backend(&[0; 32], foreign).err(),
        Some(BackendUnavailable)
    );
    let gcm = Aes256Gcm::with_backend(&[0; 32], foreign);
    assert_eq!(gcm.err(), Some(BackendUnavailable));
    let siv = Aes256GcmSiv::with_backend(&[0; 32], foreign);
    assert_eq!(siv.err(), Some(BackendUnavailable));
}

/// Both directions reject a partial block even after a valid prefix.
#[test]
fn cbc_rejects_before_writing() {
    use thin_rust_aes::InvalidBlockLength;
    let cipher = Aes256Cbc::new(&[7; 32]);
    let mut rng = thin_rust_testkit::rng::SplitMix64::new(0x4342_4301);
    let mut next_iv = || core::array::from_fn(|_| rng.next_u64().to_le_bytes()[0]);
    for length in [1, 15, 17, 47] {
        let iv = next_iv();
        let mut data = [4; 48];
        let expected = Err(InvalidBlockLength {
            length,
            block_len: 16,
        });
        assert_eq!(cipher.encrypt_in_place(&iv, &mut data[..length]), expected);
        assert_eq!(data, [4; 48]);
        assert_eq!(cipher.decrypt_in_place(&iv, &mut data[..length]), expected);
        assert_eq!(data, [4; 48]);
    }
    let iv = next_iv();
    assert_eq!(cipher.encrypt_in_place(&iv, &mut []), Ok(()));
    assert_eq!(cipher.decrypt_in_place(&iv, &mut []), Ok(()));
}
