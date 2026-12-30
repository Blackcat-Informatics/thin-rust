// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Why a key or a signature was refused.

use core::fmt::{self, Display, Formatter};

use thin_rust_error::StructuredError;

/// Why the bytes of a key were refused.
///
/// Structured inspection reports the codes `ecdsa-invalid-length` with the byte
/// counts `expected` and `actual`, `ecdsa-invalid-prefix` with the unsigned
/// number `prefix`, and `ecdsa-coordinate-out-of-range`, `ecdsa-not-on-curve`
/// and `ecdsa-scalar-out-of-range`, which have no field.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum KeyError {
    /// A public key has the wrong number of bytes.
    InvalidLength {
        /// The number of bytes of a compressed public key.
        expected: usize,
        /// The number of bytes given.
        actual: usize,
    },
    /// The first byte of a public key is neither 2 nor 3.
    InvalidPrefix {
        /// The first byte.
        prefix: u8,
    },
    /// The `x` of a public key is not below the prime of the field.
    CoordinateOutOfRange,
    /// No point of the curve has the `x` of a public key.
    NotOnCurve,
    /// A signing key is zero or not below the order of the group.
    ScalarOutOfRange,
}

impl Display for KeyError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match *self {
            Self::InvalidLength { expected, actual } => {
                write!(f, "expected {expected} bytes and found {actual}")
            }
            Self::InvalidPrefix { prefix } => {
                write!(
                    f,
                    "the first byte of a public key is 2 or 3 and was {prefix}"
                )
            }
            Self::CoordinateOutOfRange => {
                f.write_str("the x of the public key is not below the prime of the field")
            }
            Self::NotOnCurve => f.write_str("no point of the curve has the x of the public key"),
            Self::ScalarOutOfRange => {
                f.write_str("the signing key is zero or not below the order of the group")
            }
        }
    }
}

impl core::error::Error for KeyError {}

impl StructuredError for KeyError {
    thin_rust_error::error_visit! {
        InvalidLength { expected, actual } => "ecdsa-invalid-length" {
            "expected" => ByteCount(*expected as u128),
            "actual" => ByteCount(*actual as u128),
        },
        InvalidPrefix { prefix } => "ecdsa-invalid-prefix" {
            "prefix" => Unsigned(u128::from(*prefix)),
        },
        CoordinateOutOfRange => "ecdsa-coordinate-out-of-range" {},
        NotOnCurve => "ecdsa-not-on-curve" {},
        ScalarOutOfRange => "ecdsa-scalar-out-of-range" {},
    }
}

/// Why a signature was refused.
///
/// Structured inspection reports the codes `ecdsa-r-out-of-range`,
/// `ecdsa-s-out-of-range`, `ecdsa-high-s` and `ecdsa-mismatch`. None has a
/// field.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum VerifyError {
    /// `r` is zero or not below the order of the group.
    ROutOfRange,
    /// `s` is zero or not below the order of the group.
    SOutOfRange,
    /// `s` is above half the order, which `verify` and `verify_digest` refuse.
    HighS,
    /// The signature is not one of this key on this digest.
    Mismatch,
}

impl Display for VerifyError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(match *self {
            Self::ROutOfRange => "r of the signature is zero or not below the order",
            Self::SOutOfRange => "s of the signature is zero or not below the order",
            Self::HighS => "s of the signature is above half the order",
            Self::Mismatch => "the signature does not match the public key and the message",
        })
    }
}

impl core::error::Error for VerifyError {}

impl StructuredError for VerifyError {
    thin_rust_error::error_visit! {
        ROutOfRange => "ecdsa-r-out-of-range" {},
        SOutOfRange => "ecdsa-s-out-of-range" {},
        HighS => "ecdsa-high-s" {},
        Mismatch => "ecdsa-mismatch" {},
    }
}
