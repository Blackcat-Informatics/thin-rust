// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Write and read a message in caller buffers, read it again in pieces and
//! observe a refusal with its offset.

#![forbid(unsafe_code)]

use thin_rust_base64::{
    Base64Decoder, Base64Error, Whitespace, decode_to_slice, decode_url_to_slice, encode_to_slice,
    encode_url_to_slice,
};

fn main() {
    let mut text = [0; 8];
    assert_eq!(encode_to_slice(b"fooba", &mut text), Ok(8));
    assert_eq!(&text, b"Zm9vYmE=");

    let mut bytes = [0; 5];
    assert_eq!(
        decode_to_slice(&text, Whitespace::Refuse, &mut bytes),
        Ok(5)
    );
    assert_eq!(&bytes, b"fooba");

    let mut url = [0; 7];
    assert_eq!(encode_url_to_slice(b"fooba", &mut url), Ok(7));
    assert_eq!(&url, b"Zm9vYmE");
    assert_eq!(decode_url_to_slice(&url, &mut bytes), Ok(5));

    let mut reader = Base64Decoder::new(Whitespace::Skip);
    let mut pieces = [0; 3];
    assert_eq!(reader.feed(b"Zm9\n", &mut pieces), Ok(0));
    assert_eq!(reader.feed(b"v", &mut pieces), Ok(3));
    assert_eq!(&pieces, b"foo");
    assert_eq!(reader.finish(), Ok(()));

    assert_eq!(
        decode_to_slice(b"AR==", Whitespace::Refuse, &mut bytes),
        Err(Base64Error::NonzeroUnusedBits { offset: 1 })
    );
}
