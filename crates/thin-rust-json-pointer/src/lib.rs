// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! JSON Pointer as RFC 6901 defines it: a pointer is `""` or a sequence of
//! `/`-prefixed reference tokens, and a token writes `~` as `~0` and `/` as
//! `~1`.
//!
//! ```
//! use thin_rust_json_pointer::{Tokens, encode_token_to_slice, validate};
//!
//! assert_eq!(validate("/a~1b/m~0n"), Ok(()));
//! let mut tokens = Tokens::new("/a~1b/m~0n").expect("a valid pointer");
//! let raw = tokens.next().expect("a first token");
//! assert_eq!(raw, "a~1b");
//!
//! let mut out = [0; 4];
//! assert_eq!(encode_token_to_slice("a/b", &mut out), Ok(4));
//! assert_eq!(&out, b"a~1b");
//! ```
//!
//! Reading is strict: a nonempty pointer starts with `/`, and `~` is followed
//! by `0` or `1` and nothing else. A pointer that the reader refuses reports
//! the byte offset of the fault. Nothing is allocated, and the caller holds
//! all storage.

#![forbid(unsafe_code)]
#![no_std]

mod error;
mod token;

pub use error::PointerError;
pub use token::{
    Tokens, decode_token_to_slice, decoded_len, encode_pointer_pieces, encode_token_pieces,
    encode_token_to_slice, encoded_token_len, validate,
};

/// Compiles the examples of the README as documentation tests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeExamples;
