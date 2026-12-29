// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! MIME transfer codecs: Base64 bodies of RFC 2045 and encoded words of
//! RFC 2047, in caller buffers.
//!
//! [`encode_base64_body`] writes a body in lines of at most 76 characters.
//! [`decode_base64_body`] reads one, and the caller says with [`Foreign`] what
//! happens to a character outside the alphabet.
//!
//! [`EncodedWord::parse`] checks the grammar of one encoded word and borrows
//! its charset and text. [`EncodedWord::decode_to_slice`] writes the decoded
//! bytes, and [`encode_word`] writes a word.
//!
//! The caller decides where in a header a word is read, sets the limits and
//! converts decoded bytes to text. This crate converts no charset. Every
//! refusal carries a byte offset where one applies, and writes nothing.

#![forbid(unsafe_code)]
#![no_std]

mod body;
mod word;

pub use body::{
    Foreign, MAX_BODY_LINE, base64_body_decoded_len, base64_body_encoded_len, decode_base64_body,
    encode_base64_body,
};
pub use word::{EncodedWord, Encoding, MAX_WORD, WordError, encode_word, encoded_word_len};
