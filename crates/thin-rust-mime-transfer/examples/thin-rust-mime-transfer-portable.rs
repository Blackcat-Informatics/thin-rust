// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Write and read a Base64 body and an encoded word, and observe refusals
//! with their offsets.

#![forbid(unsafe_code)]

use thin_rust_base64::Base64Error;
use thin_rust_mime_transfer::{
    EncodedWord, Encoding, Foreign, WordError, decode_base64_body, encode_base64_body, encode_word,
};

fn main() -> Result<(), WordError> {
    // A body of 60 bytes takes one full line and four characters.
    let body = [b'x'; 60];
    let mut text = [0; 96];
    assert_eq!(encode_base64_body(&body, &mut text), Ok(82));
    assert_eq!(&text[76..82], b"\r\neHh4");
    let mut bytes = [0; 60];
    assert_eq!(
        decode_base64_body(&text[..82], Foreign::Refuse, &mut bytes),
        Ok(60)
    );
    assert_eq!(bytes, body);

    // The caller decides what a character outside the alphabet means.
    assert_eq!(
        decode_base64_body(b"eH!h4", Foreign::Ignore, &mut bytes),
        Ok(3)
    );
    assert_eq!(
        decode_base64_body(b"eH!h4", Foreign::Refuse, &mut bytes),
        Err(Base64Error::InvalidByte {
            offset: 2,
            byte: b'!'
        })
    );

    let mut word = [0; 75];
    let len = encode_word(
        b"utf-8",
        Encoding::QuotedPrintable,
        "caf\u{e9} au lait".as_bytes(),
        &mut word,
    )?;
    assert_eq!(&word[..len], b"=?utf-8?Q?caf=C3=A9_au_lait?=");
    let parsed = EncodedWord::parse(&word[..len])?;
    assert_eq!(parsed.charset(), b"utf-8");
    let len = parsed.decode_to_slice(&mut bytes)?;
    assert_eq!(&bytes[..len], "caf\u{e9} au lait".as_bytes());

    assert_eq!(
        EncodedWord::parse(b"=?utf-8?X?a?="),
        Err(WordError::InvalidEncoding { offset: 8 })
    );
    Ok(())
}
