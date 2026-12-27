// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The published answers, at once and in parts.

#![forbid(unsafe_code)]

use thin_rust_md5::Md5;

/// The test suite of RFC 1321, appendix A.5. With its padding a message of up
/// to 55 bytes fills one block. The messages of 62 and 80 bytes fill two, the
/// first because the length does not fit behind it and the second because it
/// is longer than a block.
const SUITE: [(&str, &str); 7] = [
    ("", "d41d8cd98f00b204e9800998ecf8427e"),
    ("a", "0cc175b9c0f1b6a831c399e269772661"),
    ("abc", "900150983cd24fb0d6963f7d28e17f72"),
    ("message digest", "f96b697d7cb7938d525a2f31aaf161d0"),
    (
        "abcdefghijklmnopqrstuvwxyz",
        "c3fcd3d76192e4007dfb496cca67e13b",
    ),
    (
        "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789",
        "d174ab98d277d9f5a5611c2c9f419d9f",
    ),
    (
        "12345678901234567890123456789012345678901234567890123456789012345678901234567890",
        "57edf4a22be3c955ac49da2e2107b67a",
    ),
];

fn digits(digest: [u8; Md5::OUTPUT_LEN]) -> String {
    format!("{:032x}", u128::from_be_bytes(digest))
}

/// The digest of `message` in two parts at every split. One hasher takes each
/// message after the other.
fn check_every_split(message: &[u8], expected: &str) {
    let mut hasher = Md5::new();
    for split in 0..=message.len() {
        let (first, second) = message.split_at(split);
        hasher.update(first);
        hasher.update(second);
        let found = digits(hasher.finalize_reset());
        assert_eq!(found, expected, "{} bytes at {split}", message.len());
    }
}

#[test]
fn rfc_1321_test_suite_at_once_and_at_every_split() {
    for (message, expected) in SUITE {
        assert_eq!(digits(Md5::digest(message.as_bytes())), expected);
        check_every_split(message.as_bytes(), expected);
    }
}

/// Long enough for whole blocks in both parts, with a partial block between
/// them.
#[test]
fn every_split_of_several_blocks_gives_the_digest_of_the_whole() {
    let message: Vec<u8> = (0..=u8::MAX).cycle().take(300).collect();
    check_every_split(&message, &digits(Md5::digest(&message)));
}

/// A split before the padding boundary or a full block must not add a
/// separator. Reset also discards the bytes of an unfinished prefix.
#[test]
fn parts_and_forks_obey_the_same_padding_and_reset_rules() {
    let bytes: Vec<u8> = (0..65).collect();
    let mut prefix = Md5::new();
    prefix.update(&bytes[..54]);
    let mut stream = prefix.clone();
    stream.reset();
    assert_eq!(stream.finalize_reset(), Md5::digest_parts([]));
    for end in [55, 56, 63, 64, 65] {
        let tail = &bytes[54..end];
        let expected = Md5::digest(&bytes[..end]);
        let mut fork = prefix.clone();
        fork.update(tail);
        assert_eq!(fork.finalize(), expected);
        assert_eq!(Md5::digest_parts([&bytes[..54], &[], tail]), expected);
        stream.update(&bytes[..end]);
        assert_eq!(stream.finalize_reset(), expected);
        assert_eq!(stream.finalize_reset(), Md5::digest(b""));
    }
}
