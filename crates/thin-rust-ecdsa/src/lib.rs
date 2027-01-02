// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! ECDSA over P-256 and secp256k1 with SHA-256, and its verification over
//! P-384 with SHA-384 and over P-521 with SHA-512.
//!
//! | Curve | Module | Operations |
//! |---|---|---|
//! | P-256, also called secp256r1 and prime256v1 | [`p256`] | Sign and verify |
//! | secp256k1 | [`secp256k1`] | Sign and verify |
//! | P-384, also called secp384r1 | [`p384`] | Verify |
//! | P-521, also called secp521r1 | [`p521`] | Verify |
//!
//! Each module has a `VerifyingKey` and a `Signature`, and the first two have a
//! `SigningKey`. The curves share no type, so a key of one cannot meet a
//! signature of another.
//!
//! ```
//! use thin_rust_ecdsa::secp256k1::{Signature, SigningKey, VerifyingKey};
//!
//! let key = SigningKey::from_bytes(&[7; 32])?;
//! let public: [u8; 33] = key.verifying_key().to_bytes();
//! let signature: [u8; 64] = key.sign(b"a commit").to_bytes();
//!
//! let public = VerifyingKey::from_bytes(&public)?;
//! assert!(public.verify(b"a commit", &Signature::from_bytes(&signature)).is_ok());
//! # Ok::<(), thin_rust_ecdsa::KeyError>(())
//! ```
//!
//! # Formats
//!
//! On P-256 and secp256k1 a signature is the 64 bytes `r ‖ s`, most significant
//! first. A public key is the compressed form of SEC 1, section 2.3.3, in 33
//! bytes. A signing key is its number in 32 bytes. These two modules read no
//! DER and no uncompressed point.
//!
//! On P-384 and P-521 a public key is the uncompressed form of SEC 1, section
//! 2.3.3: the byte 4 and two coordinates, in 97 or 133 bytes. A signature is
//! `r ‖ s` in 96 or 132 bytes, or `SEQUENCE { r INTEGER, s INTEGER }` in DER,
//! which is read strictly. These two modules read no compressed point.
//!
//! The crate reads no PEM and no JSON Web Key.
//!
//! # Two rules for `s`
//!
//! Where `(r, s)` is a signature, `(r, n − s)` is one too, with `n` the order of
//! the group. `sign` gives the value of `s` that is at most `(n − 1)/2`.
//! `verify` accepts that value alone, as the
//! [AT Protocol](https://atproto.com/specs/cryptography) requires for its signed
//! data. `verify_any_s` accepts both, for formats that state no such rule, such
//! as JSON Web Signatures. P-384 and P-521 accept both, as X.509 does.
//!
//! # What the caller supplies
//!
//! The crate makes no key: the caller draws 32 random bytes and draws again in
//! the rare case that they are refused. A signature needs no randomness, since
//! its nonce follows from the key and the digest by RFC 6979 with HMAC-SHA-256.
//! One key belongs to one curve and one algorithm. P-384 and P-521 have no
//! signing key.
//!
//! # Secrets
//!
//! Signing and the derivation of a public key run in time that does not depend
//! on the key. No branch and no address follows from the key, the nonce or a
//! value made from them:
//!
//! - The scalar arithmetic reads each row of its table whole, chooses by mask,
//!   uses addition formulas without exceptional cases and inverts by a fixed
//!   power.
//! - The nonce of RFC 6979 is chosen by mask from a fixed number of candidates,
//!   all of which every signature derives. How many of them are out of range
//!   does not show.
//!
//! Three outcomes show in the time, and none tells of a key in use. Making a key
//! shows whether its bytes are a valid key. A signature takes a second round if
//! no candidate serves, with a chance below `2^−127`, or if `r` or `s` is zero,
//! with a chance near `2^−255`. The nonces of the first round are then
//! discarded.
//!
//! The claim is about the source and holds as far as the compiler keeps it and
//! the processor multiplies whole words in constant time, which some small
//! processors and a WebAssembly engine do not promise. It does not cover power
//! use, radiation or induced faults. The length of a message shows, and
//! verification takes variable time on inputs that are public.
//!
//! Dropping a signing key overwrites its scalar in place. After a call
//! that uses the scalar, the crate writes zeros to 16 KiB of stack space
//! or 64 KiB with debug assertions. This is a best effort. The compiler
//! controls stack layout and register use. Copies can remain in registers,
//! on the stack and where a key was moved from. The caller retains the
//! original key bytes, message and digest.
//!
//! # The `std` feature
//!
//! The crate links `core` only. The default feature `std` is that of
//! `thin-rust-sha2`: it asks the processor at run time whether it has
//! instructions for its hashes. The feature adds no item and changes no result.
//!
//! No operation allocates, panics or reads an environment variable, and the
//! crate contains no unsafe code.

#![forbid(unsafe_code)]
#![no_std]

mod api;
mod curve;
mod ecdsa;
mod error;
mod fixed_base;
mod limbs;
mod modular;
mod nonce;
pub mod p256;
pub mod p384;
pub mod p521;
mod point;
pub mod secp256k1;
mod secret;
mod table;
#[cfg(test)]
mod tests;
mod variable_time;
mod wide;
mod wide_api;

pub use error::{KeyError, VerifyError};

/// Compiles the examples of the README as documentation tests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeExamples;
