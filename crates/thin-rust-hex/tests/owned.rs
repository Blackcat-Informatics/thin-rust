// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The owned forms give what the caller-buffer forms give.

#![forbid(unsafe_code)]

mod support;

use support::{digits, sample};
use thin_rust_hex::{
    Digest32, HexError, decode, decode_canonical, encode, encode_into, encode_upper,
    encode_upper_into,
};

#[test]
fn owned_renderings_are_whole_and_read_back() {
    for len in [
        0, 1, 2, 31, 32, 33, 127, 128, 129, 255, 256, 257, 511, 512, 513, 1000,
    ] {
        let data = sample(len, 23);
        let (lower, upper) = (digits(&data, false), digits(&data, true));
        assert_eq!(encode(&data), lower, "length {len}");
        assert_eq!(encode_upper(&data), upper, "length {len}");
        let mut text = String::from("x:");
        encode_into(&data, &mut text);
        encode_upper_into(&data, &mut text);
        assert_eq!(text, format!("x:{lower}{upper}"));
        assert_eq!(decode(&lower).as_ref(), Ok(&data));
        assert_eq!(decode(&upper).as_ref(), Ok(&data));
        assert_eq!(decode_canonical(&lower), Ok(data));
    }
}

/// A zero byte keeps its two digits, wherever it stands.
#[test]
fn owned_renderings_keep_zero_digits() {
    assert_eq!(encode(&[0, 0, 1]), "000001");
    assert_eq!(encode(&[0; 32]), "0".repeat(64));
    assert_eq!(Digest32::new([0; 32]).to_hex(), "0".repeat(64));
    assert_eq!(encode_upper(&[0xff; 32]), "F".repeat(64));
}

#[test]
fn owned_readers_refuse_as_the_slice_readers_do() {
    let invalid = |offset, byte| Err(HexError::InvalidDigit { offset, byte });
    assert_eq!(decode("abc"), Err(HexError::OddLength { len: 3 }));
    assert_eq!(decode("0g"), invalid(1, b'g'));
    assert_eq!(decode("00fF"), Ok(vec![0, 0xff]));
    assert_eq!(decode_canonical("00fF"), invalid(3, b'F'));
    assert_eq!(decode_canonical("abc"), Err(HexError::OddLength { len: 3 }));
}
