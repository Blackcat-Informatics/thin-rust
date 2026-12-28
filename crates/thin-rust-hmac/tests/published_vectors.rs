// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The published vectors of both functions.
//!
//! The values are those of RFC 4231, section 4, and RFC 7914, section 11.

#![forbid(unsafe_code)]

use thin_rust_hmac::{Hmac, hmac, pbkdf2};

fn hex<const N: usize>(text: &str) -> [u8; N] {
    let mut bytes = [0; N];
    assert_eq!(thin_rust_hex::decode_to_slice(text, &mut bytes), Ok(N));
    bytes
}

fn derive<const N: usize>(password: &[u8], salt: &[u8], iterations: u32) -> [u8; N] {
    let mut out = [0; N];
    assert_eq!(pbkdf2(password, salt, iterations, &mut out), Ok(()));
    out
}

/// Every test case of RFC 4231 for SHA-256: keys shorter than a block and longer than
/// one, messages within a block and beyond it, and a code cut to 16 bytes.
#[test]
fn the_vectors_of_rfc_4231_hold() {
    let mut counted = [0; 25];
    for (byte, value) in counted.iter_mut().zip(1..) {
        *byte = value;
    }
    let cases: [(&[u8], &[u8], &str); 7] = [
        (
            &[0x0b; 20],
            b"Hi There",
            "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7",
        ),
        (
            b"Jefe",
            b"what do ya want for nothing?",
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843",
        ),
        (
            &[0xaa; 20],
            &[0xdd; 50],
            "773ea91e36800e46854db8ebd09181a72959098b3ef8c122d9635514ced565fe",
        ),
        (
            &counted,
            &[0xcd; 50],
            "82558a389a443c0ea4cc819899f2083a85f0faa3e578f8077a2e3ff46729665b",
        ),
        (
            &[0x0c; 20],
            b"Test With Truncation",
            "a3b6167473100ee06e0c796c2955552b",
        ),
        (
            &[0xaa; 131],
            b"Test Using Larger Than Block-Size Key - Hash Key First",
            "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54",
        ),
        (
            &[0xaa; 131],
            b"This is a test using a larger than block-size key and a larger than block-size \
              data. The key needs to be hashed before being used by the HMAC algorithm.",
            "9b09ffa71b942fcb27635fbcd5b0e944bfdc63644f0713938a7f51535c3a35e2",
        ),
    ];
    for (number, (key, message, expected)) in (1..).zip(cases) {
        let mut code = [0; 32];
        let len = expected.len() / 2;
        assert_eq!(
            thin_rust_hex::decode_to_slice(expected, &mut code[..len]),
            Ok(len)
        );
        assert_eq!(hmac(key, message)[..len], code[..len], "test case {number}");
    }
}

/// A message in parts gives the code of the whole, wherever it is split, for a key
/// that fills the block and for one beside that length.
#[test]
fn a_message_in_parts_gives_the_code_of_the_whole() {
    let message = [0x5a; 150];
    for len in [0, 63, 64, 65] {
        let key = &[0xc3; 65][..len];
        let keyed = Hmac::new(key);
        let whole = hmac(key, &message);
        for split in [0, 1, 55, 56, 64, 128, 150] {
            let mut state = keyed.clone();
            state.update(&message[..split]);
            state.update(&message[split..]);
            assert_eq!(
                state.finalize_reset(),
                whole,
                "a key of {len}, split at {split}"
            );
        }
    }
}

/// After a code, and beside an unfinished clone, a value goes on as a fresh one: the next
/// code is that of the second message alone.
#[test]
fn a_value_goes_on_under_its_key_after_a_code() {
    for key in [&[0xc3; 32][..], &[0xc3; 100]] {
        for first in [0, 5, 64, 200] {
            let first = &[0x5a; 200][..first];
            let mut state = Hmac::new(key);
            state.update(first);
            let mut unfinished = state.clone();
            unfinished.update(b"never finished");
            assert_eq!(state.finalize_reset(), hmac(key, first));
            for second in [&b"the second message"[..], &[], &[0xa5; 130]] {
                state.update(second);
                assert_eq!(state.finalize_reset(), hmac(key, second));
            }
        }
    }
}

/// `clone_from` gives the key and the place in the message of its source, whatever the
/// value held, and leaves the source as it was.
#[test]
fn a_value_becomes_a_clone_of_another_in_place() {
    for held in [&b""[..], b"held", &[1; 100]] {
        let mut source = Hmac::new(b"key of the source");
        source.update(b"one, ");
        let mut state = Hmac::new(b"another key");
        state.update(held);
        state.clone_from(&source);
        for state in [&mut state, &mut source] {
            state.update(b"two");
            assert_eq!(
                state.finalize_reset(),
                hmac(b"key of the source", b"one, two")
            );
            assert_eq!(state.finalize_reset(), hmac(b"key of the source", b""));
        }
    }
}

#[test]
fn the_vectors_of_rfc_7914_hold() {
    let one = "55ac046e56e3089fec1691c22544b605f94185216dde0465e68b9d57c20dacbc\
               49ca9cccf179b645991664b39d77ef317c71b845b1e30bd509112041d3a19783";
    assert_eq!(derive(b"passwd", b"salt", 1), hex::<64>(one));
    let many = "4ddcd8f60b98be21830cee5ef22701f9641a4418d04c0414aeff08876b34ab56\
                a1d425a1225833549adb841b51c9b3176a272bdebba1d078478f62b397f33c8d";
    assert_eq!(derive(b"Password", b"NaCl", 80_000), hex::<64>(many));
}

/// The last block of an output is cut and no byte beside it differs.
#[test]
fn a_shorter_output_is_the_beginning_of_a_longer_one() {
    let whole: [u8; 96] = derive(b"password", b"salt", 3);
    for len in [0, 1, 31, 32, 33, 64, 95] {
        let mut out = [0; 96];
        assert_eq!(pbkdf2(b"password", b"salt", 3, &mut out[..len]), Ok(()));
        assert_eq!(out[..len], whole[..len]);
        assert_eq!(out[len..], [0; 96][len..]);
    }
}
