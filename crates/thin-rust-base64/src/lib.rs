// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Base64 as RFC 4648 section 4 defines it: the alphabet `A–Z a–z 0–9 + /`
//! with `=` padding, written into buffers the caller owns.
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
//! Reading is strict: padding is required, the unused bits of a padded group
//! are zero and nothing follows the padding, so each byte string has one
//! accepted spelling apart from the white space that [`Whitespace::Skip`]
//! admits. A refusal of the text carries its byte offset, counted from the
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

pub use decode::{Base64Decoder, Whitespace, decode_to_slice, decoded_len};
pub use encode::{encode_to_slice, encoded_len};
pub use error::Base64Error;

/// Compiles the examples of the README as documentation tests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeExamples;
