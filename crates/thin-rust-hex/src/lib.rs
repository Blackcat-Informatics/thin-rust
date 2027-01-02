// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Base16 (RFC 4648 §8): a strict hexadecimal encoder, decoder and digit
//! reader, and a 32-byte digest value.
//!
//! | Operation | Items |
//! |---|---|
//! | render, lowercase | [`Lower`] (`Display`), [`encode_to_slice`], [`byte_digits`], `encode`, `encode_into` |
//! | render, uppercase | [`Upper`] (`Display`), [`encode_upper_to_slice`], [`byte_digits_upper`], `encode_upper`, `encode_upper_into` |
//! | read, either case | [`decode_to_slice`], [`decoded_len`], [`decode_32`], [`nibble`], [`parse_u32`], `decode` |
//! | read, canonical lowercase | [`decode_canonical_to_slice`], [`decode_32_canonical`], [`nibble_canonical`], `decode_canonical` |
//! | validate once and iterate | [`decoded_bytes`], [`decoded_bytes_canonical`] |
//! | decode a stream in parts | [`HexDecoder`] |
//! | reuse the input buffer | [`decode_in_place`], [`decode_canonical_in_place`] |
//! | a 32-byte digest | [`Digest32`] |
//! | run one named encoding path | [`HexBackend`] |
//!
//! Each byte renders as two digits, high nibble first, with no separator and
//! no prefix. Lowercase is the usual rendering of a digest or a content
//! address. Uppercase is the canonical form some grammars specify (the
//! `xsd:hexBinary` canonical representation, a percent-encoding triplet, a
//! `\u00XX` escape).
//!
//! ```
//! use thin_rust_hex::{HexError, Lower, Upper, decode_to_slice, encode_to_slice, nibble};
//!
//! let mut digits = [0; 12];
//! assert_eq!(encode_to_slice(b"foobar", &mut digits), Ok("666f6f626172"));
//! let mut bytes = [0; 2];
//! assert_eq!(decode_to_slice("0fA0", &mut bytes), Ok(2));
//! assert_eq!(bytes, [0x0f, 0xa0]);
//! assert_eq!(
//!     decode_to_slice("0fAg", &mut bytes),
//!     Err(HexError::InvalidDigit { offset: 3, byte: b'g' })
//! );
//! assert_eq!(format!("sha256:{}", Lower(&[0x00, 0xff])), "sha256:00ff");
//! assert_eq!(Upper(&[0x0f, 0xa0]).to_string(), "0FA0");
//! assert_eq!(nibble(b'e'), Some(14));
//! ```
//!
//! # Reading
//!
//! Two lexical spaces are read, because two are specified:
//!
//! * **either case** ([`decode_to_slice`], [`decode_32`], [`nibble`]): RFC
//!   4648 §8 calls base16 case-insensitive, and `xsd:hexBinary`'s lexical
//!   space (XML Schema 1.1 Part 2 §3.3.15) is `([0-9a-fA-F]{2})*`;
//! * **canonical lowercase** ([`decode_canonical_to_slice`],
//!   [`decode_32_canonical`], [`nibble_canonical`]): a content address, a
//!   digest label or an escape that must have exactly one spelling per value.
//!   An uppercase digit is malformed there like any other non-digit byte, so
//!   a value never has two accepted spellings.
//!
//! Every reader is strict: no sign, no `0x` prefix, no whitespace, no
//! separator, and an odd number of digits is refused. A refusal names what is
//! wrong through [`HexError`], with the offset where the operation cannot go
//! on.
//!
//! # The `std` feature
//!
//! The crate links `core` only. The default feature `std` adds the items that
//! return or extend an owned value (`encode`, `encode_upper`, `encode_into`,
//! `encode_upper_into`, `decode`, `decode_canonical` and `Digest32::to_hex`)
//! and asks the processor which encoding paths it can run. Without the
//! feature the paths are those the build target enables. Every other item is
//! the same in both forms, and so is every result. No environment variable is
//! read.
//!
//! # Cost
//!
//! Every item outside the owned ones allocates nothing. A returned owned
//! value is one allocation of its exact size, and a refused read allocates
//! nothing. `encode_into` and `encode_upper_into` reserve room once with
//! `String::reserve`: at most one allocation, which can exceed the text.
//!
//! Rendering maps each nibble to its digit by comparisons only: `n + b'0'` is
//! the digit for `n <= 9`, and a letter adds a constant selected by a
//! compare mask, with no branch and no table load, so the loop lowers to
//! packed byte compares, adds and an interleave on every vector target, the
//! baseline x86-64 SSE2 included. It is the one body per length class:
//!
//! * up to [`SHORT_MAX`] bytes (every SHA-1, SHA-256 and BLAKE3 digest), the
//!   loop runs inline at the call site with no selection and no indirect
//!   call;
//! * longer inputs run [`HexBackend::selected`]: AVX2 or else SSSE3 `pshufb`
//!   on x86-64, NEON `tbl` on 64-bit Arm and wasm `i8x16.swizzle` in a
//!   `simd128` build. The AVX2 kernel hands the tail after its last whole
//!   step to the SSSE3 kernel. The tail of every other kernel, that one
//!   included, runs in the portable loop.
//!
//! Readers classify up to 16 digits at a time using unsigned range tests.
//! The either-case readers fold `A`–`F` onto `a`–`f` with `b | 0x20`
//! before the letter test. The fixed readers fold the rejection
//! accumulator once for all 64 digits. The variable-length readers stop at
//! the first bad block and locate the offending byte from its rejection mask.
//! They validate before allocating or writing any output.
//!
//! No reader or renderer runs in constant time by contract. Do not rely on
//! this crate to hide a secret from an observer of time.
//!
//! # Unsafe code
//!
//! The private `kernel` module is the only one that may contain unsafe code,
//! and only where that is the optimal form. The portable path, which
//! WebAssembly uses without `simd128`, is built on every target and writes
//! the same digits without unsafe code. On a native target two more blocks
//! hand the digits out as text without a UTF-8 check of what was just
//! written. A WebAssembly build makes that check and contains no unsafe code.

#![deny(unsafe_code)]
#![no_std]

#[cfg(feature = "std")]
extern crate std;

mod backend;
mod decode;
mod digest;
mod encode;
mod error;
#[cfg_attr(
    not(target_family = "wasm"),
    expect(
        unsafe_code,
        reason = "the optimal form beside a safe base path: each block carries its proof"
    )
)]
mod kernel;

pub use backend::HexBackend;
pub use decode::{
    HexDecoder, decode_32, decode_32_canonical, decode_canonical_in_place,
    decode_canonical_to_slice, decode_in_place, decode_to_slice, decoded_bytes,
    decoded_bytes_canonical, decoded_len, nibble, nibble_canonical, parse_u32,
};
#[cfg(feature = "std")]
pub use decode::{decode, decode_canonical};
pub use digest::Digest32;
pub use encode::{
    Lower, SHORT_MAX, Upper, byte_digits, byte_digits_upper, encode_to_slice, encode_upper_to_slice,
};
#[cfg(feature = "std")]
pub use encode::{encode, encode_into, encode_upper, encode_upper_into};
pub use error::HexError;

/// Compiles the examples of the README as documentation tests.
#[cfg(all(doctest, feature = "std"))]
#[doc = include_str!("../README.md")]
struct ReadmeExamples;
