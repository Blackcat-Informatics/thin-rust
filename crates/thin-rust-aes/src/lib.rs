// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Authenticated encryption with AES-256 in GCM and GCM-SIV.
//!
//! This version has the portable form alone. It runs in time independent of the key
//! and the text and allocates nothing.

#![forbid(unsafe_code)]
#![no_std]

#[cfg(any(test, feature = "std"))]
extern crate std;

mod aead;
mod backend;
mod bitslice;
mod error;
mod field;
mod kernel;
mod modes;
mod portable;

pub use aead::{Aes256Gcm, Aes256GcmSiv};
pub use backend::Backend;
pub use error::{BackendUnavailable, Error};

/// The number of bytes of a key.
pub const KEY_LEN: usize = 32;
/// The number of bytes of a nonce.
pub const NONCE_LEN: usize = 12;
/// The number of bytes of a tag.
pub const TAG_LEN: usize = 16;
