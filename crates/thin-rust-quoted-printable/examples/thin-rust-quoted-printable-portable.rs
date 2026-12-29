// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Encode a body in a caller buffer, decode it back, and observe a refusal
//! with its offset.

#![forbid(unsafe_code)]

use thin_rust_quoted_printable::{
    QuotedPrintableError, decode_to_slice, encode_to_slice, encoded_len,
};

fn main() {
    let body = b"caf\xc3\xa9 = tea \r\n";
    let mut text = [0; 64];
    let expected = b"caf=C3=A9 =3D tea=20\r\n";
    assert_eq!(encode_to_slice(body, &mut text), Ok(expected.len()));
    assert_eq!(encoded_len(body), expected.len());
    assert_eq!(&text[..expected.len()], expected);

    let mut bytes = [0; 32];
    assert_eq!(
        decode_to_slice(&text[..expected.len()], &mut bytes),
        Ok(body.len())
    );
    assert_eq!(&bytes[..body.len()], body);

    let mut scratch = [0; 8];
    assert_eq!(
        decode_to_slice(b"a=3d", &mut scratch),
        Err(QuotedPrintableError::InvalidEscape { offset: 1 })
    );
}
