// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! HKDF with HMAC-SHA-256, RFC 5869.

use core::fmt::{self, Display, Formatter};

use thin_rust_error::StructuredError;

use crate::TAG_LEN;
use crate::hmac::Keyed;
use crate::secret::{COVERED, Secret};

/// The longest output of [`hkdf_expand`] and [`hkdf`] in bytes: 255 blocks of 32 bytes,
/// the limit of RFC 5869.
pub const HKDF_MAX_OUTPUT_LEN: usize = 255 * TAG_LEN;

/// Why [`hkdf_expand`] or [`hkdf`] derived nothing.
///
/// Structured inspection reports the code `hkdf-output-too-long` with the unsigned
/// fields `length` and `limit`, both in bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HkdfError {
    /// The output is longer than [`HKDF_MAX_OUTPUT_LEN`].
    OutputTooLong {
        /// The length of the output that the caller passed, in bytes.
        length: usize,
    },
}

impl Display for HkdfError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::OutputTooLong { length } => write!(
                f,
                "the output of {length} bytes is longer than the limit of {HKDF_MAX_OUTPUT_LEN}"
            ),
        }
    }
}

impl core::error::Error for HkdfError {}

impl StructuredError for HkdfError {
    thin_rust_error::error_visit! {
        OutputTooLong { length } => "hkdf-output-too-long" {
            "length" => Unsigned(*length as u128),
            "limit" => Unsigned(HKDF_MAX_OUTPUT_LEN as u128),
        },
    }
}

fn check(length: usize) -> Result<(), HkdfError> {
    if length > HKDF_MAX_OUTPUT_LEN {
        return Err(HkdfError::OutputTooLong { length });
    }
    Ok(())
}

/// The first step of HKDF: makes the 32-byte pseudorandom key from input key material,
/// as RFC 5869, section 2.2, states.
///
/// The salt and the input key material may have any length. An empty salt is the absent
/// salt of the RFC and gives the result of 32 zero bytes. The salt need not be secret.
///
/// The call does not allocate or panic. It overwrites its working state and the stack
/// that it used before it returns. The crate documentation gives the limits of that.
/// The returned key belongs to the caller.
///
/// ```
/// // Test case 3 of RFC 5869: no salt.
/// let key = thin_rust_hmac::hkdf_extract(&[], &[0x0b; 22]);
/// assert_eq!(key[..4], [0x19, 0xef, 0x24, 0xa3]);
/// assert_eq!(key, thin_rust_hmac::hkdf_extract(&[0; 32], &[0x0b; 22]));
/// ```
#[must_use]
pub fn hkdf_extract(salt: &[u8], input_key_material: &[u8]) -> [u8; TAG_LEN] {
    // The key lies above the stack that `covered` overwrites, so it is overwritten here
    // once the caller has its copy.
    let mut key = Secret([0; TAG_LEN]);
    thin_rust_stack::covered::<COVERED>(|| extract(salt, input_key_material, &mut key.0));
    key.0
}

/// The second step of HKDF: fills `out` from a pseudorandom key and `info`, as RFC 5869,
/// section 2.3, states.
///
/// `pseudorandom_key` is as a rule the result of [`hkdf_extract`]. The RFC asks for at
/// least 32 bytes. The call accepts any length and treats the bytes as the key of HMAC.
/// `info` names the use of the output and may be empty. Different values of `info` give
/// unrelated outputs under one key.
///
/// A shorter output is the beginning of a longer one. An empty `out` stays empty and is
/// no error. The call does not allocate or panic. It overwrites its working state and
/// the stack that it used before it returns. The crate documentation gives the limits of
/// that.
///
/// ```
/// use thin_rust_hmac::{HkdfError, hkdf_expand, hkdf_extract};
///
/// let root = hkdf_extract(b"salt of this store", b"root key material");
/// let mut entry = [0; 32];
/// hkdf_expand(&root, b"entry 7", &mut entry)?;
/// let mut other = [0; 32];
/// hkdf_expand(&root, b"entry 8", &mut other)?;
/// assert_ne!(entry, other);
/// # Ok::<(), HkdfError>(())
/// ```
///
/// # Errors
///
/// [`HkdfError::OutputTooLong`] where `out` is longer than [`HKDF_MAX_OUTPUT_LEN`].
/// `out` is then unchanged.
pub fn hkdf_expand(pseudorandom_key: &[u8], info: &[u8], out: &mut [u8]) -> Result<(), HkdfError> {
    check(out.len())?;
    thin_rust_stack::covered::<COVERED>(|| expand(pseudorandom_key, info, out));
    Ok(())
}

/// Both steps of HKDF-SHA-256, RFC 5869: fills `out` from a salt, input key material and
/// `info`.
///
/// The result equals [`hkdf_expand`] under the key of [`hkdf_extract`]. The pseudorandom
/// key between the two steps stays inside the call and is overwritten. Use the two steps
/// to derive several outputs from one key, which takes the input key material in once.
///
/// An empty salt is the absent salt of the RFC. An empty `out` stays empty and is no
/// error. The call does not allocate or panic. It overwrites its working state and the
/// stack that it used before it returns. The crate documentation gives the limits of
/// that.
///
/// ```
/// use thin_rust_hmac::{HkdfError, hkdf};
///
/// // Test case 1 of RFC 5869.
/// let salt = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12];
/// let info = [0xf0, 0xf1, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8, 0xf9];
/// let mut key = [0; 4];
/// hkdf(&salt, &[0x0b; 22], &info, &mut key)?;
/// assert_eq!(key, [0x3c, 0xb2, 0x5f, 0x25]);
///
/// let refused = hkdf(&salt, &[0x0b; 22], &info, &mut [0; 8161]);
/// assert_eq!(refused, Err(HkdfError::OutputTooLong { length: 8161 }));
/// # Ok::<(), HkdfError>(())
/// ```
///
/// # Errors
///
/// [`HkdfError::OutputTooLong`] where `out` is longer than [`HKDF_MAX_OUTPUT_LEN`].
/// `out` is then unchanged.
pub fn hkdf(
    salt: &[u8],
    input_key_material: &[u8],
    info: &[u8],
    out: &mut [u8],
) -> Result<(), HkdfError> {
    check(out.len())?;
    thin_rust_stack::covered::<COVERED>(|| {
        let mut key = Secret([0; TAG_LEN]);
        extract(salt, input_key_material, &mut key.0);
        expand(&key.0, info, out);
    });
    Ok(())
}

/// Section 2.2 of RFC 5869: HMAC of the input key material under the salt. HMAC fills a
/// short key with zeros, so the empty salt is the salt of 32 zero bytes.
fn extract(salt: &[u8], input_key_material: &[u8], key: &mut [u8; TAG_LEN]) {
    let mut state = Keyed::unkeyed();
    state.take_key(salt);
    state.absorb(input_key_material);
    state.finish_into(key);
}

/// Section 2.3 of RFC 5869, for an output within its limit.
fn expand(pseudorandom_key: &[u8], info: &[u8], out: &mut [u8]) {
    let mut keyed = Keyed::unkeyed();
    keyed.take_key(pseudorandom_key);
    let mut last = Secret([0; TAG_LEN]);
    // The inclusive range ends at the last block that the limit allows.
    for (index, block) in (1..=u8::MAX).zip(out.chunks_mut(TAG_LEN)) {
        let mut state = keyed.copy();
        if index > 1 {
            state.absorb(&last.0);
        }
        state.absorb(info);
        state.absorb(&[index]);
        state.finish_into(&mut last.0);
        block.copy_from_slice(&last.0[..block.len()]);
    }
}
