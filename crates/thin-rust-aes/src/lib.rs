// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! AES-256 in GCM, GCM-SIV and unpadded CBC.
//!
//! [`Aes256Gcm`] follows NIST SP 800-38D and [`Aes256GcmSiv`] follows RFC 8452, both
//! with a key of 256 bits, a nonce of 96 bits and a tag of 128 bits. Each encrypts a
//! buffer in place with a detached tag or with the tag in the final 16 bytes.
//! A failed authenticated opening clears the buffer.
//!
//! [`Aes256Cbc`] follows NIST SP 800-38A. Use it only for a protocol that requires
//! CBC and provides its own authentication. Supply a fresh unpredictable IV of
//! 16 bytes per message. CBC rejects partial blocks without changing the buffer.
//! A successful decryption gives no assurance of authenticity.
//!
//! ```
//! use thin_rust_aes::{Aes256Gcm, Error};
//!
//! let cipher = Aes256Gcm::new(&[7; 32]);
//! let mut text = *b"pay 5 to Ada";
//! let tag = cipher.encrypt_in_place_detached(&[1; 12], b"order 17", &mut text)?;
//! cipher.decrypt_in_place_detached(&[1; 12], b"order 17", &mut text, &tag)?;
//! assert_eq!(text, *b"pay 5 to Ada");
//! # Ok::<(), Error>(())
//! ```
//!
//! # What the caller supplies
//!
//! The crate makes no key and no nonce and keeps no count of messages. A key is 32
//! secret random bytes. A nonce serves one message under a key:
//!
//! - In GCM a repeated nonce shows the difference of two texts and lets an opponent
//!   forge tags. Count the messages, or keep to at most 2³² random nonces under one key,
//!   the limit of SP 800-38D, section 8.3.
//! - In GCM-SIV a repeated nonce shows only whether two messages are equal. RFC 8452,
//!   section 9, states how many messages a key can serve.
//!
//! # Secrets
//!
//! No branch and no address depends on the key or the text. The portable form computes
//! with logical operations and integer products, and the kernels with the vector, AES
//! and carry-less multiply instructions of the processor. The time of these operations
//! does not depend on their values where the processor promises that: on Arm that holds
//! with the data-independent timing bit set, and on recent Intel processors in the
//! matching operand-independent mode. The crate sets neither. The portable form also
//! needs a multiplication that takes the same time for every value. Tags are compared
//! without an early end.
//!
//! These values are overwritten:
//!
//! - the round keys and the powers of the hash key in a cipher, when it is dropped;
//! - the keys that GCM-SIV derives for one message, with their round keys and powers,
//!   before the call returns;
//! - the arrays in which the portable form keeps key stream, the state of the cipher and
//!   the words of a key expansion, before the call returns.
//!
//! These are not:
//!
//! - values in registers;
//! - copies that the compiler makes on the stack of values that have no register. While
//!   a call works, those can be round keys, the first two of which are the key itself,
//!   the keys of the message and powers of the hash key. After a call a kernel can also
//!   leave the block that masks the tag, which with the tag gives an equation in the
//!   hash key, and blocks of the text and of the key stream;
//! - the copy that stays behind when the caller moves a cipher, and the caller's own copy
//!   of the key. Keep a cipher in the place where `new` puts it, and clear the key.
//!
//! In GCM and GCM-SIV an opening decrypts while it checks. The buffer holds text that nobody has
//! authenticated until the call returns, and zeros after a failure.
//!
//! # Backends
//!
//! [`Aes256Gcm::new`] takes the fastest [`Backend`] of the processor, once for the key.
//! With the default feature `std` it asks the standard library what the processor has.
//! Without `std` it takes what the build target states. Every backend gives the same
//! results.
//!
//! All unsafe code stands in one module that calls the processor instructions. A
//! WebAssembly build has the portable form alone and contains none. The crate does not
//! build for x86-64 targets without hardware floating point, such as
//! `x86_64-unknown-none`, because the compiler refuses the vector types there.
//!
//! No operation allocates, panics or reads an environment variable.

#![deny(unsafe_code)]
#![no_std]

#[cfg(any(test, feature = "std"))]
extern crate std;

mod aead;
mod backend;
mod bitslice;
mod cbc;
mod error;
mod field;
#[cfg_attr(
    any(
        target_arch = "x86_64",
        all(target_arch = "aarch64", target_endian = "little")
    ),
    expect(
        unsafe_code,
        reason = "the optimal form beside a safe base path: each block carries its proof"
    )
)]
mod kernel;
mod modes;
mod portable;

pub use aead::{Aes256Gcm, Aes256GcmSiv};
pub use backend::Backend;
pub use cbc::{Aes256Cbc, BLOCK_LEN, IV_LEN, InvalidBlockLength};
pub use error::{BackendUnavailable, Error};

/// The number of bytes of a key.
pub const KEY_LEN: usize = 32;
/// The number of bytes of a nonce.
pub const NONCE_LEN: usize = 12;
/// The number of bytes of a tag.
pub const TAG_LEN: usize = 16;
