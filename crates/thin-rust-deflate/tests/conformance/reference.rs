// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Streams of another implementation.
//!
//! The compressed bytes were made with zlib 1.3.1 through Python 3.13.5, run as
//! a program: `zlib.compressobj` with raw output for the DEFLATE streams and
//! `gzip.compress` with a zero time for the member. No byte comes from the
//! encoder of this crate.

use crate::support::decode;
use thin_rust_deflate::gzip;

const TEXT: &[u8] = b"Two implementations can agree on a standard, expose an ambiguity or \
uncover a defect that a shared implementation reproduces everywhere. ";

/// The text in one dynamic block, at level 9.
const DYNAMIC: &str = "5d8cc10dc3300c0357e10041a7e902aac5c6066acb90e5a4d9beceb73f0277c7e76928\
b57f58d942a2581b48d220bb93b03530429a8aeb067ebb0de2c6f555f659e28239664b76d097aa7c3305224bdc6116\
a7feddc3d9dd74260e7055d799e97ce007";

fn bytes(digits: &str) -> Vec<u8> {
    let value = |digit: u8| char::from(digit).to_digit(16).unwrap_or_default();
    let (pairs, _) = digits.as_bytes().as_chunks::<2>();
    pairs
        .iter()
        .filter_map(|&[high, low]| u8::try_from(value(high) * 16 + value(low)).ok())
        .collect()
}

#[test]
fn the_three_block_types_of_another_encoder_decode() {
    let lines = b"<s> <p> <o> .\n".repeat(64);
    for (packed, expected) in [
        (
            "011400ebff54776f20696d706c656d656e746174696f6e7320",
            &TEXT[..20],
        ),
        ("4b4c4a4e842100", b"abcabcabcabc"),
        (DYNAMIC, TEXT),
        ("b329b653b02900e27c3b053d2e9b51de286f9447471e00", &lines),
    ] {
        assert_eq!(decode(&bytes(packed)).as_deref(), Ok(expected));
    }
}

#[test]
fn a_member_of_another_encoder_decodes() {
    let mut member = bytes("1f8b08000000000002ff");
    member.extend(bytes(DYNAMIC));
    member.extend(bytes("785a94e489000000"));
    assert_eq!(gzip::decompress(&member).as_deref(), Ok(TEXT));
}
