// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Unpadded cipher block chaining, NIST SP 800-38A section 6.2.

use core::fmt;

use thin_rust_error::{ErrorValue, ErrorVisitor, StructuredError};

use crate::{Backend, BackendUnavailable, KEY_LEN, kernel::Cbc};

/// The number of bytes in an AES block.
pub const BLOCK_LEN: usize = 16;
/// The number of bytes in a CBC initialization vector.
pub const IV_LEN: usize = BLOCK_LEN;

/// The buffer ends with an incomplete block. Structured inspection gives
/// `aes-invalid-block-length` and the unsigned fields `length` and `block_len`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct InvalidBlockLength {
    /// The supplied byte count.
    pub length: usize,
    /// The required multiple in bytes.
    pub block_len: usize,
}

impl fmt::Display for InvalidBlockLength {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "CBC requires a multiple of {} bytes, received {}",
            self.block_len, self.length
        )
    }
}

impl core::error::Error for InvalidBlockLength {}

impl StructuredError for InvalidBlockLength {
    fn visit<'e>(&'e self, visitor: &mut dyn ErrorVisitor<'e>) {
        visitor.variant("aes-invalid-block-length");
        visitor.value(Some("length"), ErrorValue::Unsigned(self.length as u128));
        visitor.value(
            Some("block_len"),
            ErrorValue::Unsigned(self.block_len as u128),
        );
    }
}

/// AES-256-CBC for protocols that require unpadded whole blocks (NIST SP 800-38A).
///
/// CBC provides confidentiality only. It cannot detect a wrong key, a wrong IV or
/// altered ciphertext. Follow the protocol's authentication and framing rules.
/// Prefer [authenticated encryption](crate::Aes256Gcm) for new protocols.
/// Each call starts a new chain with the supplied IV. No padding is added or removed.
///
/// ```
/// use thin_rust_aes::{Aes256Cbc, InvalidBlockLength};
///
/// // Fixed test inputs. Supply a fresh unpredictable IV for each real message.
/// let key = Aes256Cbc::new(&[7; 32]);
/// let iv = [3; 16];
/// let mut text = [5; 32];
/// key.encrypt_in_place(&iv, &mut text)?;
/// key.decrypt_in_place(&iv, &mut text)?;
/// assert_eq!(text, [5; 32]);
/// # Ok::<(), InvalidBlockLength>(())
/// ```
pub struct Aes256Cbc(Cbc);

impl fmt::Debug for Aes256Cbc {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Aes256Cbc { .. }")
    }
}

impl Aes256Cbc {
    /// Expands the key once and selects the backend for this build and processor.
    #[must_use]
    pub fn new(key: &[u8; KEY_LEN]) -> Self {
        Cbc::fastest(key, Self)
    }

    /// Expands the key for a named backend.
    ///
    /// # Errors
    ///
    /// Returns [`BackendUnavailable`] if the build or processor cannot run it.
    pub fn with_backend(key: &[u8; KEY_LEN], backend: Backend) -> Result<Self, BackendUnavailable> {
        Cbc::of(key, backend, Self)
    }

    /// Encrypts whole blocks with a fresh unpredictable IV. An empty buffer is valid.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidBlockLength`] without changing any byte for a partial block.
    pub fn encrypt_in_place(
        &self,
        iv: &[u8; IV_LEN],
        buffer: &mut [u8],
    ) -> Result<(), InvalidBlockLength> {
        self.apply(iv, buffer, false)
    }

    /// Decrypts whole blocks with the original IV. An empty buffer is valid.
    /// Success says nothing about authenticity.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidBlockLength`] without changing any byte for a partial block.
    pub fn decrypt_in_place(
        &self,
        iv: &[u8; IV_LEN],
        buffer: &mut [u8],
    ) -> Result<(), InvalidBlockLength> {
        self.apply(iv, buffer, true)
    }

    fn apply(
        &self,
        iv: &[u8; IV_LEN],
        buffer: &mut [u8],
        decrypt: bool,
    ) -> Result<(), InvalidBlockLength> {
        let length = buffer.len();
        let (blocks, rest) = buffer.as_chunks_mut::<BLOCK_LEN>();
        if !rest.is_empty() {
            return Err(InvalidBlockLength {
                length,
                block_len: BLOCK_LEN,
            });
        }
        self.0.run(iv, blocks, decrypt);
        Ok(())
    }
}
