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
    bytes: [u8; SIGNATURE_LENGTH],
}

impl Signature {
    /// Takes the 64 bytes `R ‖ S`.
    #[must_use]
    pub const fn from_bytes(bytes: &[u8; SIGNATURE_LENGTH]) -> Self {
        Self { bytes: *bytes }
    }

    /// Takes `R` and `S`.
    #[must_use]
    pub const fn from_components(r: [u8; 32], s: [u8; 32]) -> Self {
        let mut bytes = [0; SIGNATURE_LENGTH];
        let (first, last) = bytes.split_at_mut(32);
        first.copy_from_slice(&r);
        last.copy_from_slice(&s);
        Self { bytes }
    }

    /// The 64 bytes `R ‖ S`.
    #[must_use]
    pub const fn to_bytes(&self) -> [u8; SIGNATURE_LENGTH] {
        self.bytes
    }

    /// Borrows the 64 bytes `R ‖ S` in wire order.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; SIGNATURE_LENGTH] {
        &self.bytes
    }

    /// The encoded point `R`.
    #[must_use]
    pub const fn r_bytes(&self) -> &[u8; 32] {
        &self.bytes.as_chunks::<32>().0[0]
    }

    /// The integer `S` in little-endian order.
    #[must_use]
    pub const fn s_bytes(&self) -> &[u8; 32] {
        &self.bytes.as_chunks::<32>().0[1]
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
        write!(f, "Signature({})", Lower(self.as_bytes()))
    }
}

/// The slice as an array, or a refusal that names both lengths.
pub(crate) fn sized<const N: usize>(bytes: &[u8]) -> Result<&[u8; N], SignatureError> {
    bytes.as_array().ok_or(SignatureError::InvalidLength {
        expected: N,
        actual: bytes.len(),
    })
}
