// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The public contract: the RFC 4648 vectors, every refusal with its offset,
//! and reading in pieces.

#![forbid(unsafe_code)]

use thin_rust_base64::{
    Base64Decoder, Base64Error, Whitespace, decode_to_slice, decoded_len, encode_to_slice,
    encoded_len,
};

/// RFC 4648 section 10.
const VECTORS: [(&[u8], &[u8]); 7] = [
    (b"", b""),
    (b"f", b"Zg=="),
    (b"fo", b"Zm8="),
    (b"foo", b"Zm9v"),
    (b"foob", b"Zm9vYg=="),
    (b"fooba", b"Zm9vYmE="),
    (b"foobar", b"Zm9vYmFy"),
];

#[test]
fn rfc_vectors_hold_in_both_directions() {
    for (bytes, text) in VECTORS {
        let mut out = [0; 8];
        assert_eq!(encode_to_slice(bytes, &mut out), Ok(text.len()));
        assert_eq!(&out[..text.len()], text);
        assert_eq!(decoded_len(text, Whitespace::Refuse), Ok(bytes.len()));
        assert_eq!(
            decode_to_slice(text, Whitespace::Refuse, &mut out),
            Ok(bytes.len())
        );
        assert_eq!(&out[..bytes.len()], bytes);
    }
}

#[test]
fn every_byte_value_round_trips_at_every_tail_length() {
    let mut bytes = [0; 258];
    for (byte, value) in bytes.iter_mut().zip((0..=u8::MAX).cycle()) {
        *byte = value;
    }
    for len in [255, 256, 257, 258] {
        let (mut text, mut back) = ([0; 344], [0; 258]);
        let written = encode_to_slice(&bytes[..len], &mut text).unwrap();
        assert_eq!(Some(written), encoded_len(len));
        assert_eq!(
            decode_to_slice(&text[..written], Whitespace::Refuse, &mut back),
            Ok(len)
        );
        assert_eq!(back[..len], bytes[..len]);
    }
    assert_eq!(encoded_len(usize::MAX), None);
}

#[test]
fn a_pad_with_zero_unused_bits_decodes_and_a_nonzero_one_is_refused() {
    let mut out = [0; 1];
    assert_eq!(
        decode_to_slice(b"AQ==", Whitespace::Refuse, &mut out),
        Ok(1)
    );
    assert_eq!(out, [0x01]);
    assert_eq!(
        decode_to_slice(b"AR==", Whitespace::Refuse, &mut out),
        Err(Base64Error::NonzeroUnusedBits { offset: 1 })
    );
}

#[test]
fn malformed_text_is_refused_at_its_offset_and_writes_nothing() {
    use Base64Error::{
        IncompleteGroup, InvalidByte, MisplacedPadding, NonzeroUnusedBits, TrailingData,
    };
    let cases: [(&[u8], Base64Error); 15] = [
        (
            b"Zm9vZm9vZm!v",
            InvalidByte {
                offset: 10,
                byte: b'!',
            },
        ),
        (b"Zm9", IncompleteGroup { offset: 3 }),
        (b"Zg=", IncompleteGroup { offset: 3 }),
        (b"Z", IncompleteGroup { offset: 1 }),
        (b"=", MisplacedPadding { offset: 0 }),
        (b"Z===", MisplacedPadding { offset: 1 }),
        (b"Zg=v", MisplacedPadding { offset: 3 }),
        (b"AR==", NonzeroUnusedBits { offset: 1 }),
        (b"Zm9=", NonzeroUnusedBits { offset: 2 }),
        (b"Zg==Zg==", TrailingData { offset: 4 }),
        (b"Zm8==", TrailingData { offset: 4 }),
        (
            b"Zm-v",
            InvalidByte {
                offset: 2,
                byte: b'-',
            },
        ),
        (
            b"Zm_v",
            InvalidByte {
                offset: 2,
                byte: b'_',
            },
        ),
        (
            b"Zm9v\n",
            InvalidByte {
                offset: 4,
                byte: b'\n',
            },
        ),
        (
            b"Zm\xc3\xa9",
            InvalidByte {
                offset: 2,
                byte: 0xc3,
            },
        ),
    ];
    for (text, refusal) in cases {
        let mut out = [0xaa; 8];
        assert_eq!(
            decode_to_slice(text, Whitespace::Refuse, &mut out),
            Err(refusal),
            "{text:?}"
        );
        assert_eq!(out, [0xaa; 8]);
    }
}

#[test]
fn skipped_white_space_is_the_four_characters_and_no_other() {
    let mut out = [0; 4];
    let text = b" Z\tm\r9\nvY g=\r\n= ";
    assert_eq!(decode_to_slice(text, Whitespace::Skip, &mut out), Ok(4));
    assert_eq!(&out, b"foob");
    for byte in [0x0b, 0x0c, 0xa0] {
        assert_eq!(
            decoded_len(&[byte], Whitespace::Skip),
            Err(Base64Error::InvalidByte { offset: 0, byte })
        );
    }
}

#[test]
fn a_short_output_is_refused_whole() {
    let mut out = [0xaa; 3];
    assert_eq!(
        decode_to_slice(b"Zm9vYg==", Whitespace::Refuse, &mut out),
        Err(Base64Error::OutputTooShort {
            needed: 4,
            available: 3
        })
    );
    assert_eq!(
        encode_to_slice(b"f", &mut out),
        Err(Base64Error::OutputTooShort {
            needed: 4,
            available: 3
        })
    );
    assert_eq!(out, [0xaa; 3]);
}

#[test]
fn pieces_split_anywhere_give_the_whole_result() {
    let text = b"Zm9v\r\nYmE=";
    for first in 0..=text.len() {
        for second in first..=text.len() {
            let mut reader = Base64Decoder::new(Whitespace::Skip);
            let (mut out, mut len) = ([0; 5], 0);
            for piece in [&text[..first], &text[first..second], &text[second..]] {
                len += reader.feed(piece, &mut out[len..]).unwrap();
            }
            assert_eq!(reader.finish(), Ok(()));
            assert_eq!((&out, len), (b"fooba", 5), "{first} {second}");
        }
    }
}

#[test]
fn a_refused_piece_leaves_the_reader_as_it_was() {
    let mut reader = Base64Decoder::new(Whitespace::Refuse);
    let mut out = [0; 3];
    assert_eq!(reader.feed(b"Zm", &mut out), Ok(0));
    assert_eq!(
        reader.feed(b"9v!", &mut out),
        Err(Base64Error::InvalidByte {
            offset: 4,
            byte: b'!'
        })
    );
    assert_eq!(
        reader.feed(b"9v", &mut []),
        Err(Base64Error::OutputTooShort {
            needed: 3,
            available: 0
        })
    );
    assert_eq!(out, [0; 3]);
    assert_eq!(
        reader.finish(),
        Err(Base64Error::IncompleteGroup { offset: 2 })
    );
    assert_eq!(reader.feed(b"9v", &mut out), Ok(3));
    assert_eq!(&out, b"foo");
    assert_eq!(reader.finish(), Ok(()));
}
