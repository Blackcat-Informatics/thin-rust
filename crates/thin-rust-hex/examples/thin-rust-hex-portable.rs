// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Render and read a digest in place, observe a refusal with its offset, and
//! compare the encoding paths this build can run.

#![forbid(unsafe_code)]

use thin_rust_hex::{
    Digest32, HexBackend, HexError, decode_to_slice, encode_to_slice, encode_upper_to_slice,
};

const LONGEST: usize = 257;

/// Every path writes what the portable one writes, up to `LONGEST` bytes.
fn paths_agree() {
    let mut input = [0; LONGEST];
    for (byte, value) in input.iter_mut().zip((0..=u8::MAX).cycle()) {
        *byte = value;
    }
    let (mut expected, mut found) = ([0; 2 * LONGEST], [0; 2 * LONGEST]);
    for len in 0..=LONGEST {
        let (bytes, digits) = (&input[..len], 2 * len);
        for backend in HexBackend::all_available() {
            let portable = HexBackend::Portable.encode(bytes, &mut expected[..digits]);
            assert!(portable.is_some());
            assert!(backend.encode(bytes, &mut found[..digits]).is_some());
            assert_eq!(found, expected);
            let portable = HexBackend::Portable.encode_upper(bytes, &mut expected[..digits]);
            assert!(portable.is_some());
            assert!(backend.encode_upper(bytes, &mut found[..digits]).is_some());
            assert_eq!(found, expected);
        }
    }
}

fn main() {
    let mut reader = thin_rust_hex::HexDecoder::canonical();
    let mut byte = [0];
    assert_eq!(reader.feed(b"a", &mut []), Ok(0));
    assert_eq!(reader.finish(), Err(HexError::OddLength { len: 1 }));
    assert_eq!(reader.feed(b"b", &mut byte), Ok(1));
    assert_eq!(byte, [0xab]);
    assert_eq!(reader.finish(), Ok(()));

    let digest = Digest32::new([0xc3; 32]);
    let mut text = [0; 64];
    let Ok(rendered) = encode_to_slice(digest.as_bytes(), &mut text) else {
        unreachable!("64 digits fit")
    };
    assert_eq!(Digest32::from_hex(rendered), Some(digest));
    assert_eq!(
        encode_upper_to_slice(b"foobar", &mut [0; 12]),
        Ok("666F6F626172")
    );

    let mut bytes = [0xff; 2];
    assert_eq!(decode_to_slice("0fA0", &mut bytes), Ok(2));
    assert_eq!(bytes, [0x0f, 0xa0]);
    let refused = decode_to_slice("0f:0", &mut bytes);
    assert_eq!(
        refused,
        Err(HexError::InvalidDigit {
            offset: 2,
            byte: b':'
        })
    );
    assert_eq!(bytes, [0x0f, 0xa0]);

    let mut digits = *b"0fA0";
    assert!(thin_rust_hex::decode_canonical_in_place(&mut digits).is_err());
    assert_eq!(
        thin_rust_hex::decode_in_place(&mut digits),
        Ok(bytes.as_slice())
    );
    paths_agree();
    assert_eq!(
        HexBackend::Wasm32Simd128.is_available(),
        cfg!(all(target_arch = "wasm32", target_feature = "simd128"))
    );
}
