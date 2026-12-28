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
//! These values are overwritten where they lie:
//!
//! - the block that holds the padded key, which is also where the digest of a long key
//!   is written, before the key is taken in;
//! - in [`hmac`] and [`pbkdf2`] the two keyed hash states with every copy that a step of
//!   PBKDF2 works on, the inner digest, the value of the last step and the block of
//!   output in work, before the call returns. These calls never move a keyed state;
//! - the two states in an [`Hmac`], with the bytes of the message that wait for a whole
//!   block, where the value is when it is finalized or dropped.
//!
//! An array is overwritten with zeros and a hash state with the public initial value of
//! SHA-256. The stores are kept by `core::hint::black_box` and a compiler fence.
//! `black_box` is best effort and does not bind the compiler.
//!
//! These stay in memory or in registers:
//!
//! - **Both keyed states of an [`Hmac`], whole, wherever the value has been moved from.**
//!   [`Hmac::new`] and `clone` return it by value and [`Hmac::finalize`] takes it by
//!   value, and each of these moves can leave a copy on the stack that nothing
//!   overwrites. An optimized build leaves such copies after `new` alone. They are worth
//!   as much as the key. Where that matters, call [`hmac`] with the whole message.
//! - **Four of the eight words of the outer keyed state, after [`hmac`] and [`pbkdf2`] on
//!   the portable path.** The last compression in `thin-rust-sha2` keeps them on the
//!   stack while it works. An optimized x86-64 build shows this. With the SHA extensions
//!   the same build leaves no word of the key, of a keyed state, of the inner digest or
//!   of a step.
//! - What else a compression in `thin-rust-sha2` holds while it works: the message
//!   schedule, which for the block with the padded key gives the key, and the working
//!   variables. Later compressions of the same call reuse that place on the stack.
//! - Values in registers, and the code that [`hmac`] returns by value.
//! - What belongs to the caller: the key, the password, the message, the code and the
//!   derived key.
//!
//! The statements on the stack come from reading it after a call on x86-64. Another
//! compiler or target can leave other pieces. 64-bit Arm and WebAssembly were not read.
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
