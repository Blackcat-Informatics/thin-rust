// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Base64 as RFC 4648 defines it, written into buffers the caller owns: the
//! standard form of section 4, with the alphabet `A–Z a–z 0–9 + /` and `=`
//! padding, and the form of section 5, with the URL and filename safe alphabet
//! `A–Z a–z 0–9 - _` and no padding.
//!
//! ```
//! use thin_rust_base64::{Base64Error, Whitespace, decode_to_slice, encode_to_slice};
//!
//! let mut text = [0; 8];
//! assert_eq!(encode_to_slice(b"foob", &mut text), Ok(8));
//! assert_eq!(&text, b"Zm9vYg==");
//!
//! let mut bytes = [0; 4];
//! assert_eq!(decode_to_slice(&text, Whitespace::Refuse, &mut bytes), Ok(4));
//! assert_eq!(&bytes, b"foob");
//! assert_eq!(
//!     decode_to_slice(b"AR==", Whitespace::Refuse, &mut bytes),
//!     Err(Base64Error::NonzeroUnusedBits { offset: 1 })
//! );
//! ```
//!
//! Reading is strict, so each byte string has one accepted spelling in each
//! form. In the standard form padding is required, the unused bits of a padded
//! group are zero and nothing follows the padding; only the white space that
//! [`Whitespace::Skip`] admits varies. [`decode_url_to_slice`] refuses `=`,
//! `+`, `/` and white space, and nonzero unused bits in a short last group. A refusal of the text
//! carries its byte offset, counted from the
//! start of the stream. [`Base64Error::OutputTooShort`] reports an offset in the
//! output and [`Base64Error::LengthOverflow`] reports `usize::MAX`. No refusal
//! writes anything.
//!
//! The crate links `core` only and allocates nothing. No operation runs in
//! constant time by contract.

#![forbid(unsafe_code)]
#![no_std]

mod decode;
mod encode;
mod error;

pub use decode::{
    Base64Decoder, Whitespace, decode_to_slice, decode_url_to_slice, decoded_len, decoded_url_len,
};
pub use encode::{encode_to_slice, encode_url_to_slice, encoded_len, encoded_url_len};
pub use error::Base64Error;

/// Compiles the examples of the README as documentation tests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeExamples;
