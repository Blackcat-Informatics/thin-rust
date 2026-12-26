// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Published answers, on every path this host runs, one-shot and streaming.
//!
//! Every expected value is copied from a publication of NIST:
//!
//! * `EXAMPLES`: the messages "abc" and the one with two blocks from the
//!   example values for SHA-1 (Cryptographic Standards and Guidelines,
//!   `SHA1.pdf`), and one million "a" from FIPS 180-2 with its change notice
//!   1, appendix A.3.
//! * `CAVP` and `MONTE`: the byte-oriented test vectors of the Cryptographic
//!   Algorithm Validation Program, `shabytetestvectors.zip` with the SHA-256
//!   `929ef80b7b3418aca026643f6f248815913b60e01741a44bba9e118067f4c9b8`.
//!
//! The CAVP lengths are those around the end of a block of 64 bytes: the
//! padding fits behind 55 bytes and not behind 56.

#![forbid(unsafe_code)]

use thin_rust_hex::decode;
use thin_rust_sha1::{Sha1, Sha1Backend};

/// The answers for "abc", for the example with two blocks and for one million
/// "a".
const EXAMPLES: [&str; 3] = [
    "a9993e364706816aba3e25717850c26c9cd0d89d",
    "84983e441c3bd26ebaae4aa1f95129e5e54670f1",
    "34aa973cd4c4daa4f61eeb2bdbad27316534016f",
];

/// `SHA1ShortMsg.rsp` at 0, 1, 55, 56, 63 and 64 bytes, then the first case of
/// `SHA1LongMsg.rsp`.
const CAVP: [(&str, &str); 7] = [
    // 0 bytes
    ("", "da39a3ee5e6b4b0d3255bfef95601890afd80709"),
    // 1 byte
    ("36", "c1dfd96eea8cc2b62785275bca38ac261256e278"),
    // 55 bytes
    (
        "ec6b4a88713df27c0f2d02e738b69db43abda3921317259c864c1c386e9a5a3f533dc05f3beeb2be\
         c2aac8e06db4c6cb3cddcf697e03d5",
        "a7272e2308622ff7a339460adc61efd0ea8dabdc",
    ),
    // 56 bytes
    (
        "0321736beba578e90abc1a90aa56157d871618f6de0d764cc8c91e06c68ecd3b9de3824064503384\
         db67beb7fe012232dacaef93a000fba7",
        "aef843b86916c16f66c84d83a6005d23fd005c9e",
    ),
    // 63 bytes
    (
        "f2c76ef617fa2bfc8a4d6bcbb15fe88436fdc2165d3074629579079d4d5b86f5081ab177b4c3f530\
         376c9c924cbd421a8daf8830d0940c4fb7589865830699",
        "9f3ea255f6af95c5454e55d7354cabb45352ea0b",
    ),
    // 64 bytes
    (
        "45927e32ddf801caf35e18e7b5078b7f5435278212ec6bb99df884f49b327c6486feae46ba187dc1\
         cc9145121e1492e6b06e9007394dc33b7748f86ac3207cfe",
        "a70cfbfe7563dd0e665c7c6715a96a8d756950c0",
    ),
    // 163 bytes
    (
        "7c9c67323a1df1adbfe5ceb415eaef0155ece2820f4d50c1ec22cba4928ac656c83fe585db6a78ce\
         40bc42757aba7e5a3f582428d6ca68d0c3978336a6efb729613e8d9979016204bfd921322fdd5222\
         183554447de5e6e9bbe6edf76d7b71e18dc2e8d6dc89b7398364f652fafc734329aafa3dcd45d4f3\
         1e388e4fafd7fc6495f37ca5cbab7f54d586463da4bfeaa3bae09f7b8e9239d832b4f0a733aa609c\
         c1f8d4",
        "d8fd6a91ef3b6ced05b98358a99107c1fac8c807",
    ),
];

/// The seed and the last checkpoint of `SHA1Monte.rsp`.
const MONTE: (&str, &str) = (
    "dd4df644eaf3d85bace2b21accaa22b28821f5cd",
    "01b7be5b70ef64843a03fdbb3b247a6278d2cbe1",
);

/// `message` on every path: in one call, and in streaming pieces of `piece`
/// bytes.
fn check(message: &[u8], piece: usize, expected: &str) {
    let expected = bytes_of(expected);
    let len = message.len();
    assert_eq!(Sha1::digest(message).as_slice(), expected, "{len} bytes");
    for path in Sha1Backend::all_available() {
        let name = path.name();
        let Some(mut hasher) = Sha1::with_backend(path) else {
            unreachable!("the path is available")
        };
        let found = Sha1::digest_with_backend(path, message);
        assert_eq!(
            found.as_ref().map(<[u8; 20]>::as_slice),
            Some(expected.as_slice()),
            "{len} bytes on {name}"
        );
        for part in message.chunks(piece) {
            hasher.update(part);
        }
        assert_eq!(
            hasher.finalize().as_slice(),
            expected,
            "{len} bytes streamed on {name}"
        );
    }
}

fn bytes_of(digits: &str) -> Vec<u8> {
    match decode(digits) {
        Ok(bytes) => bytes,
        Err(_) => unreachable!("hexadecimal digits"),
    }
}

#[test]
fn nist_example_values() {
    let million = vec![b'a'; 1_000_000];
    let two_blocks = b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq";
    let messages: [&[u8]; 3] = [b"abc", two_blocks, &million];
    for (message, expected) in messages.into_iter().zip(EXAMPLES) {
        check(message, 1009, expected);
    }
}

/// Byte by byte, and in one call.
#[test]
fn cavp_messages_around_the_padding_boundaries() {
    for (message, expected) in CAVP {
        check(&bytes_of(message), 1, expected);
    }
}

/// The CAVP chain of 100,000 digests, each of the three before it. One wrong
/// answer anywhere changes the last.
#[test]
fn cavp_monte_carlo_chain() {
    let (seed, expected) = MONTE;
    let mut seed = bytes_of(seed);
    for _ in 0..100 {
        let mut last = [seed.clone(), seed.clone(), seed];
        for _ in 0..1000 {
            let next = Sha1::digest(&last.concat()).to_vec();
            last.rotate_left(1);
            last[2] = next;
        }
        [_, _, seed] = last;
    }
    assert_eq!(seed, bytes_of(expected));
}
