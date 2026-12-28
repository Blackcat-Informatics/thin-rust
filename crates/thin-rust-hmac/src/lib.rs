// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! HMAC-SHA-256 and PBKDF2-HMAC-SHA-256.
//!
//! | Operation | Item |
//! |---|---|
//! | authenticate one message under a key | [`hmac`] |
//! | authenticate a message in parts, or several messages under one key | [`Hmac`] |
//! | derive a key from a password | [`pbkdf2`] |
//!
//! HMAC (FIPS 198-1) shows that a message comes from a holder of the key and is
//! unchanged. PBKDF2 (RFC 8018, section 5.2) makes a key from a password and makes each
//! guess at the password cost as many steps as the caller chooses.
//!
//! ```
//! use thin_rust_hmac::{Hmac, hmac, pbkdf2};
//!
//! let mut key = [0; 32];
//! pbkdf2(b"correct horse", b"salt of this user", 1000, &mut key)?;
//!
//! let mut code = Hmac::new(&key);
//! code.update(b"to: Ada, ");
//! code.update(b"sum: 5");
//! assert_eq!(code.finalize(), hmac(&key, b"to: Ada, sum: 5"));
//! # Ok::<(), thin_rust_hmac::Pbkdf2Error>(())
//! ```
//!
//! # What the caller supplies
//!
//! The crate makes no key and no salt, sets no minimum for either and recommends no
//! iteration count. An HMAC key is secret random bytes, as a rule 32 of them. A salt
//! is different for each password. Choose the iteration count as high as the slowest
//! device that has to derive the key can bear.
//!
//! # Secrets
//!
//! No branch and no address depends on the key, the password, the message or a digest
//! between them. The lengths of all inputs, the length of the output and the iteration
//! count do show in the time. This holds for the source of this crate and of
//! `thin-rust-sha2`, which computes with logical operations, sums, shifts and the SHA-256
//! instructions of the processor. No measurement of timing differences backs it.
//!
//! [`hmac`], [`pbkdf2`], [`Hmac::new`], [`Hmac::update`], [`Hmac::finalize`] and the clone
//! of an [`Hmac`] each work in two steps:
//!
//! 1. The work runs in a function of its own. The padded key, the keyed hash states, the
//!    digests between them, and the steps and the sum of PBKDF2 are overwritten where they
//!    lie as soon as they are no longer used.
//! 2. When that function has returned, 2 KiB of the stack from the place where it began
//!    are overwritten with zeros, 32 KiB in a build with debug assertions. That is more
//!    than the work and all that it calls use there.
//!
//! An [`Hmac`] is overwritten where it lies when it is finalized or dropped, its states
//! with the public initial value of SHA-256 and the bytes of the message that wait for a
//! whole block with zeros.
//!
//! Both steps are best effort. The stores are kept by `core::hint::black_box`, which does
//! not bind the compiler, and the compiler decides how much of the stack a function uses.
//! The sizes are chosen from builds for x86-64, where the work uses less than 1.75 KiB at
//! the default optimization of a release and less than 24 KiB without optimization. A
//! build with neither optimization nor debug assertions uses more than is overwritten.
//!
//! These stay in memory or in registers:
//!
//! - **Both keyed states of an [`Hmac`], whole, wherever a caller has moved the value
//!   from.** The call of [`Hmac::finalize`] is such a move. They are worth as much as the
//!   key. Where that matters, call [`hmac`] with the whole message.
//! - Values in registers.
//! - What belongs to the caller: the key, the password, the message, the code and the
//!   derived key.
//!
//! After each of these calls the used stack was read in builds for x86-64, with the SHA
//! extensions and on the portable path, and the linear memory in builds for WebAssembly.
//! Nothing was found but the states of a moved [`Hmac`]. The `provenance` record of the
//! crate names the builds. 64-bit Arm was not read.
//!
//! # The `std` feature
//!
//! The crate links `core` only. The default feature `std` is that of `thin-rust-sha2`:
//! it asks the processor at run time whether it has instructions for SHA-256. Without
//! it a build takes them where the build target states them, and the portable path
//! otherwise. The feature adds no item and changes no result.
//!
//! No operation allocates, panics or reads an environment variable, and the crate
//! contains no unsafe code.

#![forbid(unsafe_code)]
#![no_std]

mod hmac;
mod pbkdf2;
mod secret;

pub use hmac::{Hmac, hmac};
pub use pbkdf2::{PBKDF2_MAX_OUTPUT_LEN, Pbkdf2Error, pbkdf2};

/// The number of bytes of a code, the digest of SHA-256.
pub const TAG_LEN: usize = 32;

/// Compiles the examples of the README as documentation tests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeExamples;
