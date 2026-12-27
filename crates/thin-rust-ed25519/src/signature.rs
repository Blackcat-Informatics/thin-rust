// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The bytes of a signature.

use core::fmt;

use thin_rust_hex::Lower;

use crate::{SIGNATURE_LENGTH, SignatureError};

/// The two halves `R` and `S` of a signature, as given.
///
/// Making one checks nothing but a length. Verification judges the content.
/// `Debug` shows the 64 bytes in lowercase hexadecimal.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Signature {
    r: [u8; 32],
    s: [u8; 32],
}

impl Signature {
    /// Takes the 64 bytes `R ‖ S`.
    #[must_use]
    pub fn from_bytes(bytes: &[u8; SIGNATURE_LENGTH]) -> Self {
        let mut signature = Self::from_components([0; 32], [0; 32]);
        let (r, s) = bytes.split_at(32);
        signature.r.copy_from_slice(r);
        signature.s.copy_from_slice(s);
        signature
    }

    /// Takes `R` and `S`.
    #[must_use]
    pub const fn from_components(r: [u8; 32], s: [u8; 32]) -> Self {
        Self { r, s }
    }

    /// The 64 bytes `R ‖ S`.
    #[must_use]
    pub fn to_bytes(&self) -> [u8; SIGNATURE_LENGTH] {
        let mut bytes = [0; SIGNATURE_LENGTH];
        let (r, s) = bytes.split_at_mut(32);
        r.copy_from_slice(&self.r);
        s.copy_from_slice(&self.s);
        bytes
    }

    /// The encoded point `R`.
    #[must_use]
    pub const fn r_bytes(&self) -> &[u8; 32] {
        &self.r
    }

    /// The integer `S` in little-endian order.
    #[must_use]
    pub const fn s_bytes(&self) -> &[u8; 32] {
        &self.s
    }
}

/// Refuses a slice of another length than 64 bytes with
/// [`SignatureError::InvalidLength`].
impl TryFrom<&[u8]> for Signature {
    type Error = SignatureError;

    fn try_from(bytes: &[u8]) -> Result<Self, SignatureError> {
        sized(bytes).map(Self::from_bytes)
    }
}

impl fmt::Debug for Signature {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Signature({}{})", Lower(&self.r), Lower(&self.s))
    }
}

/// The slice as an array, or a refusal that names both lengths.
pub(crate) fn sized<const N: usize>(bytes: &[u8]) -> Result<&[u8; N], SignatureError> {
    bytes.as_array().ok_or(SignatureError::InvalidLength {
        expected: N,
        actual: bytes.len(),
    })
}
