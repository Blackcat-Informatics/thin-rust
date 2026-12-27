// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Why a key or a signature was refused.

use core::fmt::{self, Display, Formatter};

use thin_rust_error::StructuredError;

/// Why a key, a signature or its bytes were refused.
///
/// Structured inspection reports the codes `ed25519-invalid-public-key`,
/// `ed25519-invalid-r`, `ed25519-non-canonical-s`, `ed25519-small-order` and
/// `ed25519-mismatch`, which have no field, and `ed25519-invalid-length` with
/// the byte counts `expected` and `actual`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum SignatureError {
    /// The public key is not the encoding of a point.
    InvalidPublicKey,
    /// `R` of the signature is not the encoding of a point.
    InvalidR,
    /// `S` of the signature is not below the group order.
    NonCanonicalS,
    /// The public key or `R` has small order.
    SmallOrder,
    /// The signature is not one of this key on this message.
    Mismatch,
    /// A slice has the wrong length for a key or a signature.
    InvalidLength {
        /// The number of bytes that the type has.
        expected: usize,
        /// The number of bytes in the slice.
        actual: usize,
    },
}

impl Display for SignatureError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(match *self {
            Self::InvalidPublicKey => "the public key is not the encoding of a point",
            Self::InvalidR => "R of the signature is not the encoding of a point",
            Self::NonCanonicalS => "S of the signature is not below the group order",
            Self::SmallOrder => "the public key or R of the signature has small order",
            Self::Mismatch => "the signature does not match the public key and the message",
            Self::InvalidLength { expected, actual } => {
                return write!(f, "expected {expected} bytes and found {actual}");
            }
        })
    }
}

impl core::error::Error for SignatureError {}

impl StructuredError for SignatureError {
    thin_rust_error::error_visit! {
        InvalidPublicKey => "ed25519-invalid-public-key" {},
        InvalidR => "ed25519-invalid-r" {},
        NonCanonicalS => "ed25519-non-canonical-s" {},
        SmallOrder => "ed25519-small-order" {},
        Mismatch => "ed25519-mismatch" {},
        InvalidLength { expected, actual } => "ed25519-invalid-length" {
            "expected" => ByteCount(*expected as u128),
            "actual" => ByteCount(*actual as u128),
        },
    }
}

/// Why [`VerifyingKey::verify_encoded_strict`](crate::VerifyingKey::verify_encoded_strict)
/// refused a signature.
///
/// Structured inspection reports the codes
/// `ed25519-encoded-non-canonical-scalar`, `ed25519-encoded-small-order-key`,
/// `ed25519-encoded-small-order-nonce` and `ed25519-encoded-equation-failed`.
/// None has a field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum EncodedVerificationError {
    /// `S` of the signature is not below the group order.
    NonCanonicalScalar,
    /// The public key encodes a point of small order.
    SmallOrderKey,
    /// `R` of the signature encodes a point of small order.
    SmallOrderNonce,
    /// The public key or `R` is not the encoding of a point, or the equation
    /// does not hold.
    EquationFailed,
}

impl Display for EncodedVerificationError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NonCanonicalScalar => "S is not below the group order",
            Self::SmallOrderKey => "the public key has small order",
            Self::SmallOrderNonce => "R has small order",
            Self::EquationFailed => "the verification equation does not hold",
        })
    }
}

impl core::error::Error for EncodedVerificationError {}

impl StructuredError for EncodedVerificationError {
    thin_rust_error::error_visit! {
        NonCanonicalScalar => "ed25519-encoded-non-canonical-scalar" {},
        SmallOrderKey => "ed25519-encoded-small-order-key" {},
        SmallOrderNonce => "ed25519-encoded-small-order-nonce" {},
        EquationFailed => "ed25519-encoded-equation-failed" {},
    }
}
