// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Encoded words of RFC 2047 at the published grammar and examples.

#![forbid(unsafe_code)]

use thin_rust_mime_transfer::{
    EncodedWord, Encoding, MAX_WORD, WordError, encode_word, encoded_word_len,
};

fn decode(word: &[u8]) -> Result<Vec<u8>, WordError> {
    let parsed = EncodedWord::parse(word)?;
    let mut out = vec![0; parsed.decoded_len()?];
    assert_eq!(parsed.decode_to_slice(&mut out), Ok(out.len()));
    Ok(out)
}

#[test]
fn q_word_decodes_a_hex_escape_to_its_byte() {
    // RFC 2047, section 8: the example of a word in a From header.
    let word = EncodedWord::parse(b"=?ISO-8859-1?Q?Andr=E9?=").unwrap();
    assert_eq!(word.charset(), b"ISO-8859-1");
    assert_eq!(word.encoding(), Encoding::QuotedPrintable);
    assert_eq!(decode(b"=?ISO-8859-1?Q?Andr=E9?=").unwrap(), b"Andr\xe9");
}

#[test]
fn q_underscore_is_a_space() {
    // RFC 2047, section 8 example.
    assert_eq!(
        decode(b"=?US-ASCII?Q?Keith_Moore?=").unwrap(),
        b"Keith Moore"
    );
}

#[test]
fn b_word_decodes_base64_text() {
    // RFC 2047, section 8 example.
    assert_eq!(
        decode(b"=?ISO-8859-1?B?SWYgeW91IGNhbiByZWFkIHRoaXMgeW8=?=").unwrap(),
        b"If you can read this yo"
    );
}

#[test]
fn encoding_letter_is_read_in_either_case() {
    for word in [
        &b"=?utf-8?q?a?="[..],
        b"=?utf-8?Q?a?=",
        b"=?utf-8?b?YQ==?=",
        b"=?utf-8?B?YQ==?=",
    ] {
        assert_eq!(decode(word).unwrap(), b"a");
    }
}

#[test]
fn empty_text_is_refused_by_the_reader_and_the_writer() {
    // The grammar is `encoded-text = 1*<...>`.
    assert_eq!(
        EncodedWord::parse(b"=?x?Q??="),
        Err(WordError::EmptyText { offset: 6 })
    );
    let mut out = [0; 20];
    assert_eq!(
        encode_word(b"x", Encoding::Base64, b"", &mut out),
        Err(WordError::EmptyText { offset: 6 })
    );
}

#[test]
fn word_of_the_longest_length_is_read_and_the_next_length_is_refused() {
    let word = |len: usize| [b"=?x?Q?", b"a".repeat(len - 8).as_slice(), b"?="].concat();
    assert_eq!(decode(&word(MAX_WORD)).unwrap().len(), MAX_WORD - 8);
    assert_eq!(
        EncodedWord::parse(&word(MAX_WORD + 1)),
        Err(WordError::TooLong {
            length: MAX_WORD + 1
        })
    );
}

#[test]
fn text_without_the_delimiters_is_not_an_encoded_word() {
    assert_eq!(
        EncodedWord::parse(b"=?utf-8?Q?a"),
        Err(WordError::NotAnEncodedWord)
    );
    assert_eq!(
        EncodedWord::parse(b"plain"),
        Err(WordError::NotAnEncodedWord)
    );
    assert_eq!(
        EncodedWord::parse(b"=?x?Q?="),
        Err(WordError::NotAnEncodedWord)
    );
}

#[test]
fn encoding_other_than_b_or_q_is_refused_at_its_offset() {
    assert_eq!(
        EncodedWord::parse(b"=?utf-8?X?a?="),
        Err(WordError::InvalidEncoding { offset: 8 })
    );
}

#[test]
fn space_in_a_q_text_is_refused_at_its_offset() {
    // The text begins at offset 6; the space is its second byte.
    assert_eq!(
        decode(b"=?x?Q?a b?="),
        Err(WordError::InvalidText {
            offset: 7,
            byte: b' '
        })
    );
}

#[test]
fn question_mark_in_the_text_is_refused_at_its_offset() {
    assert_eq!(
        EncodedWord::parse(b"=?x?Q?a?b?="),
        Err(WordError::InvalidText {
            offset: 7,
            byte: b'?'
        })
    );
}

#[test]
fn escape_takes_two_hex_digits_in_either_case() {
    assert_eq!(decode(b"=?x?Q?=e9=E9?=").unwrap(), b"\xe9\xe9");
    for word in [&b"=?x?Q?a=4?="[..], b"=?x?Q?a=?=", b"=?x?Q?a=4g?="] {
        assert_eq!(decode(word), Err(WordError::InvalidEscape { offset: 7 }));
    }
}

#[test]
fn base64_text_refusal_reports_the_word_offset() {
    // The base64 text begins at offset 6; the `!` is its third byte.
    assert_eq!(
        decode(b"=?x?B?ab!c?="),
        Err(WordError::Base64 {
            offset: 8,
            cause: thin_rust_base64::Base64Error::InvalidByte {
                offset: 2,
                byte: b'!'
            },
        })
    );
}

#[test]
fn charset_with_a_special_is_refused_at_its_offset() {
    assert_eq!(
        EncodedWord::parse(b"=?a(b?Q?x?="),
        Err(WordError::InvalidCharset { offset: 3 })
    );
    // Verified erratum 506 adds the backslash to the specials.
    assert_eq!(
        EncodedWord::parse(b"=?a\\b?Q?x?="),
        Err(WordError::InvalidCharset { offset: 3 })
    );
}

#[test]
fn caller_buffer_shorter_than_the_word_is_refused() {
    let word = EncodedWord::parse(b"=?x?Q?abc?=").unwrap();
    let mut out = [0; 2];
    assert_eq!(
        word.decode_to_slice(&mut out),
        Err(WordError::OutputTooShort {
            needed: 3,
            available: 2
        })
    );
}

#[test]
fn encode_then_decode_round_trips_both_encodings() {
    let text = b"caf\xe9 = a?b_c";
    for encoding in [Encoding::QuotedPrintable, Encoding::Base64] {
        let mut out = vec![0; encoded_word_len(b"iso-8859-1", encoding, text)];
        let written = encode_word(b"iso-8859-1", encoding, text, &mut out).unwrap();
        assert_eq!(written, out.len());
        assert_eq!(decode(&out).unwrap(), text);
    }
}

#[test]
fn q_encoding_writes_space_as_underscore_and_escapes_the_rest() {
    let mut out = [0; 40];
    let written = encode_word(b"utf-8", Encoding::QuotedPrintable, b"a b=c", &mut out).unwrap();
    assert_eq!(&out[..written], b"=?utf-8?Q?a_b=3Dc?=");
}

#[test]
fn writer_fills_the_longest_word_and_refuses_the_next_length_without_writing() {
    let text = [b'a'; MAX_WORD - 7];
    let mut out = [b'.'; MAX_WORD + 1];
    assert_eq!(
        encode_word(b"x", Encoding::QuotedPrintable, &text, &mut out),
        Err(WordError::TooLong {
            length: MAX_WORD + 1
        })
    );
    let longest = &text[1..];
    assert_eq!(
        encode_word(
            b"x",
            Encoding::QuotedPrintable,
            longest,
            &mut out[..MAX_WORD - 1]
        ),
        Err(WordError::OutputTooShort {
            needed: MAX_WORD,
            available: MAX_WORD - 1
        })
    );
    assert_eq!(out, [b'.'; MAX_WORD + 1]);
    assert_eq!(
        encode_word(b"x", Encoding::QuotedPrintable, longest, &mut out),
        Ok(MAX_WORD)
    );
    assert_eq!(decode(&out[..MAX_WORD]).unwrap(), longest);
}

#[test]
fn q_writer_uses_only_the_characters_that_a_phrase_allows() {
    // RFC 2047, section 5, rule 3.
    for byte in 0..=u8::MAX {
        let mut out = [0; 11];
        let len = encode_word(b"x", Encoding::QuotedPrintable, &[byte], &mut out).unwrap();
        let text = EncodedWord::parse(&out[..len]).unwrap().text();
        let allowed = |b: &u8| b.is_ascii_alphanumeric() || b"!*+-/=_".contains(b);
        assert!(text.iter().all(allowed), "{byte:#04x} gives {text:?}");
        assert_eq!(decode(&out[..len]).unwrap(), [byte]);
    }
}
