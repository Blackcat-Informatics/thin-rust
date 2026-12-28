// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Ed25519 signatures (RFC 8032) and the function X25519 (RFC 7748).
//!
//! | Operation | Items |
//! |---|---|
//! | make a key from 32 secret random bytes | [`SigningKey::from_bytes`] |
//! | sign a message | [`SigningKey::sign`] or [`SigningKey::sign_parts`] |
//! | read a public key | [`VerifyingKey::from_bytes`] |
//! | check a signature | [`VerifyingKey::verify_strict`] or [`VerifyingKey::verify_strict_parts`] |
//! | reuse a public key for repeated checks | [`VerifyingKey::prepare`] |
//! | check one in a single call from the bytes of the key | [`VerifyingKey::verify_encoded_strict`] |
//! | agree on a secret | [`x25519()`] |
//!
//! ```
//! use thin_rust_ed25519::{SignatureError, SigningKey, VerifyingKey};
//!
//! // The caller takes 32 bytes from a source of secret random bytes.
//! let key = SigningKey::from_bytes(&[7; 32]);
//! let signature = key.sign(b"pay 5 to Ada");
//!
//! let public = VerifyingKey::from_bytes(&key.verifying_key().to_bytes())?;
//! public.verify_strict(b"pay 5 to Ada", &signature)?;
//! assert_eq!(
//!     public.verify_strict(b"pay 9 to Ada", &signature),
//!     Err(SignatureError::Mismatch),
//! );
//! # Ok::<(), SignatureError>(())
//! ```
//!
//! This is Ed25519 without a context and without a digest of the message
//! before signing. Signing is deterministic: the same key and message always
//! give the same 64 bytes. The crate takes keys from the caller and makes no
//! random bytes.
//!
//! # The verification rule
//!
//! RFC 8032 leaves two choices to a verifier, and verifiers that choose apart
//! can disagree on one signature. This crate has one rule. A signature `R ‖ S` on
//! `M` under the key `A` holds when all of these do:
//!
//! 1. `S` is below the group order `L`. A signature thus has no second form
//!    with `S + L`.
//! 2. `R` and `A` are canonical encodings of points on the curve, by section
//!    5.1.3: `y` is below `p`, there is an `x` for it, and the sign bit is clear
//!    where `x` is 0.
//! 3. Neither `A` nor `R` has small order, which means that 8 times the point is
//!    the neutral point. Under a key of small order one signature would hold for
//!    many messages.
//! 4. The encoding of `S·B − k·A` is the 32 bytes of `R`, for
//!    `k = SHA-512(R ‖ A ‖ M) mod L`. This is `S·B = R + k·A`, without the
//!    factor 8 that the RFC also admits. The digest takes the bytes as given.
//!
//! A key of mixed order, with a part of small order beside its large one, is
//! not refused as such: the equation decides.
//! [`VerifyingKey::verify_strict`] and
//! [`VerifyingKey::verify_encoded_strict`] accept the same signatures. They
//! differ in the order of the checks and so in the refusal that they name.
//!
//! # Secrets
//!
//! [`SigningKey::from_bytes`], [`SigningKey::sign`] and [`x25519()`] are written
//! to run in constant time: no branch and no memory address depends on a
//! secret. The multiples of the base point come from a table of which each step
//! reads a whole row. The compiler does not promise to keep that property, and
//! the compiled code has not been examined for it. The length of a message is
//! not secret. Verification handles public data, and its time varies.
//!
//! A [`SigningKey`] overwrites its secrets on drop. [`SigningKey::from_bytes`],
//! [`SigningKey::sign`], [`SigningKey::sign_parts`] and [`x25519()`] overwrite the
//! stack that their steps used before they return. The result alone stays,
//! where the caller receives it.
//!
//! This is best effort in safe Rust. The stores go through
//! `core::hint::black_box`, and Rust does not promise that they are kept. An
//! operation overwrites 6 KiB of stack, and 48 KiB in a build with debug
//! assertions, whose steps use more. This is tested on x86-64, on 32-bit x86 and
//! in WebAssembly. It has not been run on 64-bit Arm or any other target, where
//! the steps can use more stack than that. On the tested targets these can
//! remain:
//!
//! * the copy that moving a [`SigningKey`] can leave behind. Make the key where
//!   it stays, and pass it by reference;
//! * the caller's own copies of a seed or a scalar, of the bytes that
//!   [`SigningKey::to_bytes`] returns and of a secret from [`x25519()`];
//! * values in processor registers;
//! * parts of the steps in a build with neither optimization nor debug
//!   assertions, which uses more stack than an operation overwrites.
//!
//! # Targets
//!
//! The crate links `core` only and has no unsafe code. The default feature `std`
//! passes to `thin-rust-sha2`, which then asks the processor for a faster
//! SHA-512. It adds no item and changes no result. No environment variable is
//! read. Nothing allocates, and no function panics.

#![forbid(unsafe_code)]
#![no_std]

#[cfg(test)]
extern crate std;

#[cfg(test)]
use thin_rust_alloc_probe as _;

mod cover;
mod error;
mod field;
mod key;
mod multiply;
#[cfg(test)]
mod oracle;
mod point;
mod scalar;
mod signature;
mod tables;
mod x25519;

pub use error::{EncodedVerificationError, SignatureError};
pub use key::{PreparedVerifyingKey, SigningKey, VerifyingKey};
pub use signature::Signature;
pub use x25519::x25519;

/// The number of bytes of a secret key.
pub const SECRET_KEY_LENGTH: usize = 32;
/// The number of bytes of a public key.
pub const PUBLIC_KEY_LENGTH: usize = 32;
/// The number of bytes of a signature.
pub const SIGNATURE_LENGTH: usize = 64;

/// Compiles the examples of the README as documentation tests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeExamples;
