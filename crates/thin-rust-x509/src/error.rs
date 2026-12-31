// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The refusals of the reader.

use core::fmt;

use thin_rust_error::{StructuredError, error_visit};

/// Why a certificate is refused. Each variant names the offset of the first byte
/// that caused the refusal, from the start of the certificate.
///
/// Structured inspection reports the codes `x509-too-long`, `x509-truncated`,
/// `x509-malformed`, `x509-unexpected-tag`, `x509-trailing`,
/// `x509-non-minimal-integer`, `x509-negative-serial`, `x509-serial-too-long`,
/// `x509-unsupported-version`, `x509-algorithm-mismatch`,
/// `x509-unsupported-signature-algorithm`, `x509-unsupported-public-key`,
/// `x509-unsupported-curve`, `x509-unused-bits`, `x509-unsupported-field`,
/// `x509-invalid-boolean`, `x509-too-many-extensions`,
/// `x509-duplicate-extension`, `x509-unknown-critical-extension`,
/// `x509-invalid-string`, `x509-unsupported-string` and `x509-invalid-time`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum CertificateError {
    /// The input has more bytes than a certificate may have.
    TooLong {
        /// The number of bytes in the input.
        length: usize,
        /// The limit.
        limit: usize,
    },
    /// A length runs past its container or past the input.
    Truncated {
        /// The offset of the element whose length runs past its end.
        offset: usize,
    },
    /// A tag, a length or a value is not in the DER encoding, a set is not in the order
    /// of DER, an element is empty where its type requires content, or the information
    /// of a statement nests too deeply.
    Malformed {
        /// The offset of the byte that is not DER.
        offset: usize,
    },
    /// An element has another tag than the one its position requires.
    UnexpectedTag {
        /// The offset of the element.
        offset: usize,
        /// The tag that the position requires.
        expected: u8,
        /// The tag that the element has.
        found: u8,
    },
    /// The container holds bytes after its last required element.
    Trailing {
        /// The offset of the first byte beyond it.
        offset: usize,
    },
    /// An integer has a leading byte that DER does not allow.
    NonMinimalInteger {
        /// The offset of the content of the integer.
        offset: usize,
    },
    /// The serial number is negative.
    NegativeSerial {
        /// The offset of the content of the serial number.
        offset: usize,
    },
    /// The serial number has more than 20 content bytes.
    SerialTooLong {
        /// The offset of the content of the serial number.
        offset: usize,
        /// The number of content bytes.
        length: usize,
    },
    /// The version is not 3.
    UnsupportedVersion {
        /// The offset of the version integer, or of the position where it is absent.
        offset: usize,
        /// The version that the certificate states, where it states one.
        version: u8,
    },
    /// The signature algorithm of the certificate and of its to-be-signed part differ.
    AlgorithmMismatch {
        /// The offset of the algorithm in the to-be-signed part.
        offset: usize,
    },
    /// The signature algorithm is not ECDSA with SHA-256, SHA-384 or SHA-512.
    UnsupportedSignatureAlgorithm {
        /// The offset of the object identifier of the algorithm.
        offset: usize,
    },
    /// The public key is not an elliptic-curve key.
    UnsupportedPublicKey {
        /// The offset of the object identifier of the key algorithm.
        offset: usize,
    },
    /// The curve is not P-256, P-384 or P-521.
    UnsupportedCurve {
        /// The offset of the object identifier of the curve.
        offset: usize,
    },
    /// A bit string has unused bits, or its unused-bit count is not in its first byte.
    UnusedBits {
        /// The offset of the content of the bit string.
        offset: usize,
    },
    /// The certificate has a unique identifier, which this reader does not take.
    UnsupportedField {
        /// The offset of the field.
        offset: usize,
    },
    /// A boolean is not `TRUE` as DER spells it, or a `FALSE` appears where DER
    /// omits it.
    InvalidBoolean {
        /// The offset of the content of the boolean.
        offset: usize,
    },
    /// The extensions are more than the reader takes in one certificate.
    TooManyExtensions {
        /// The offset of the first extension beyond the limit.
        offset: usize,
    },
    /// Two extensions have the same object identifier.
    DuplicateExtension {
        /// The offset of the second extension.
        offset: usize,
    },
    /// A critical extension is not one that this reader knows.
    UnknownCriticalExtension {
        /// The offset of the object identifier of the extension.
        offset: usize,
    },
    /// A string is not valid for its type: bytes that are not UTF-8, not ASCII, or not
    /// in the printable set.
    InvalidString {
        /// The offset of the content of the string.
        offset: usize,
    },
    /// A name attribute has a string type that this reader does not take: anything but
    /// `UTF8String`, `PrintableString` and `IA5String`.
    UnsupportedString {
        /// The offset of the tag of the string.
        offset: usize,
    },
    /// A time is not a `UTCTime` or `GeneralizedTime` of the form RFC 5280 gives, or it has
    /// a field outside its range, or a `GeneralizedTime` appears before 2050.
    InvalidTime {
        /// The offset of the content of the time.
        offset: usize,
    },
}

impl CertificateError {
    /// The offset of the byte that caused the refusal. An input over the size limit
    /// reports offset 0, and a missing version reports the position where it belongs.
    ///
    /// ```
    /// use thin_rust_x509::CertificateError;
    ///
    /// let refused = CertificateError::Trailing { offset: 9 };
    /// assert_eq!(refused.offset(), 9);
    /// ```
    #[must_use]
    pub const fn offset(&self) -> usize {
        match *self {
            Self::TooLong { .. } => 0,
            Self::Truncated { offset }
            | Self::Malformed { offset }
            | Self::UnexpectedTag { offset, .. }
            | Self::Trailing { offset }
            | Self::NonMinimalInteger { offset }
            | Self::NegativeSerial { offset }
            | Self::SerialTooLong { offset, .. }
            | Self::UnsupportedVersion { offset, .. }
            | Self::AlgorithmMismatch { offset }
            | Self::UnsupportedSignatureAlgorithm { offset }
            | Self::UnsupportedPublicKey { offset }
            | Self::UnsupportedCurve { offset }
            | Self::UnusedBits { offset }
            | Self::UnsupportedField { offset }
            | Self::InvalidBoolean { offset }
            | Self::TooManyExtensions { offset }
            | Self::DuplicateExtension { offset }
            | Self::UnknownCriticalExtension { offset }
            | Self::InvalidString { offset }
            | Self::UnsupportedString { offset }
            | Self::InvalidTime { offset } => offset,
        }
    }
}

/// Why a chain is refused. A chain is a list of at most [`MAX_CHAIN_CERTIFICATES`](crate::MAX_CHAIN_CERTIFICATES)
/// certificates, and each certificate is read as [`Certificate::parse`](crate::Certificate::parse)
/// reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ChainError {
    /// The list has more certificates than the limit. Nothing is read.
    TooManyCertificates {
        /// The number of certificates in the list.
        count: usize,
        /// The limit.
        limit: usize,
    },
    /// The certificate at `index` is refused.
    Certificate {
        /// The position of the certificate in the list.
        index: usize,
        /// The refusal of that certificate.
        error: CertificateError,
    },
}

impl fmt::Display for ChainError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::TooManyCertificates { count, limit } => {
                write!(
                    f,
                    "the chain has {count} certificates, the limit is {limit}"
                )
            }
            Self::Certificate { index, error } => {
                write!(f, "certificate {index} of the chain is refused: {error}")
            }
        }
    }
}

impl core::error::Error for ChainError {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::TooManyCertificates { .. } => None,
            Self::Certificate { error, .. } => Some(error),
        }
    }
}

impl fmt::Display for CertificateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::TooLong { length, limit } => {
                write!(
                    f,
                    "the certificate has {length} bytes, the limit is {limit}"
                )
            }
            Self::Truncated { offset } => write!(f, "a length at byte {offset} runs past its end"),
            Self::Malformed { offset } => write!(f, "byte {offset} is not DER"),
            Self::UnexpectedTag {
                offset,
                expected,
                found,
            } => write!(
                f,
                "the element at byte {offset} has tag {found:#04x}, expected {expected:#04x}"
            ),
            Self::Trailing { offset } => write!(f, "unexpected bytes from byte {offset}"),
            Self::NonMinimalInteger { offset } => {
                write!(f, "the integer at byte {offset} is not minimal")
            }
            Self::NegativeSerial { offset } => {
                write!(f, "the serial number at byte {offset} is negative")
            }
            Self::SerialTooLong { offset, length } => write!(
                f,
                "the serial number at byte {offset} has {length} bytes, the limit is 20"
            ),
            Self::UnsupportedVersion { offset, version } => {
                write!(f, "version {version} at byte {offset} is not 3")
            }
            Self::AlgorithmMismatch { offset } => write!(
                f,
                "the signature algorithm at byte {offset} differs from the certificate's"
            ),
            Self::UnsupportedSignatureAlgorithm { offset } => write!(
                f,
                "the signature algorithm at byte {offset} is not ECDSA with SHA-2"
            ),
            Self::UnsupportedPublicKey { offset } => {
                write!(
                    f,
                    "the public key at byte {offset} is not an elliptic-curve key"
                )
            }
            Self::UnsupportedCurve { offset } => {
                write!(f, "the curve at byte {offset} is not P-256, P-384 or P-521")
            }
            Self::UnusedBits { offset } => {
                write!(f, "the bit string at byte {offset} has unused bits")
            }
            Self::UnsupportedField { offset } => {
                write!(f, "the field at byte {offset} is not supported")
            }
            Self::InvalidBoolean { offset } => {
                write!(f, "the boolean at byte {offset} is not DER")
            }
            Self::TooManyExtensions { offset } => {
                write!(f, "an extension at byte {offset} is beyond the limit")
            }
            Self::DuplicateExtension { offset } => {
                write!(f, "the extension at byte {offset} repeats an earlier one")
            }
            Self::UnknownCriticalExtension { offset } => {
                write!(f, "the critical extension at byte {offset} is not known")
            }
            Self::InvalidString { offset } => {
                write!(f, "the string at byte {offset} is not valid for its type")
            }
            Self::UnsupportedString { offset } => {
                write!(f, "the string type at byte {offset} is not supported")
            }
            Self::InvalidTime { offset } => write!(f, "the time at byte {offset} is not valid"),
        }
    }
}

impl core::error::Error for CertificateError {}

/// The codes start with `x509-`. Every offset, count and limit is an unsigned number,
/// and the byte counts of the certificate are byte counts.
impl StructuredError for CertificateError {
    error_visit! {
        TooLong { length, limit } => "x509-too-long" {
            "length" => ByteCount(*length as u128),
            "limit" => ByteCount(*limit as u128),
        },
        Truncated { offset } => "x509-truncated" {
            "offset" => Unsigned(*offset as u128),
        },
        Malformed { offset } => "x509-malformed" {
            "offset" => Unsigned(*offset as u128),
        },
        UnexpectedTag { offset, expected, found } => "x509-unexpected-tag" {
            "offset" => Unsigned(*offset as u128),
            "expected" => Unsigned(u128::from(*expected)),
            "found" => Unsigned(u128::from(*found)),
        },
        Trailing { offset } => "x509-trailing" {
            "offset" => Unsigned(*offset as u128),
        },
        NonMinimalInteger { offset } => "x509-non-minimal-integer" {
            "offset" => Unsigned(*offset as u128),
        },
        NegativeSerial { offset } => "x509-negative-serial" {
            "offset" => Unsigned(*offset as u128),
        },
        SerialTooLong { offset, length } => "x509-serial-too-long" {
            "offset" => Unsigned(*offset as u128),
            "length" => ByteCount(*length as u128),
        },
        UnsupportedVersion { offset, version } => "x509-unsupported-version" {
            "offset" => Unsigned(*offset as u128),
            "version" => Unsigned(u128::from(*version)),
        },
        AlgorithmMismatch { offset } => "x509-algorithm-mismatch" {
            "offset" => Unsigned(*offset as u128),
        },
        UnsupportedSignatureAlgorithm { offset } => "x509-unsupported-signature-algorithm" {
            "offset" => Unsigned(*offset as u128),
        },
        UnsupportedPublicKey { offset } => "x509-unsupported-public-key" {
            "offset" => Unsigned(*offset as u128),
        },
        UnsupportedCurve { offset } => "x509-unsupported-curve" {
            "offset" => Unsigned(*offset as u128),
        },
        UnusedBits { offset } => "x509-unused-bits" {
            "offset" => Unsigned(*offset as u128),
        },
        UnsupportedField { offset } => "x509-unsupported-field" {
            "offset" => Unsigned(*offset as u128),
        },
        InvalidBoolean { offset } => "x509-invalid-boolean" {
            "offset" => Unsigned(*offset as u128),
        },
        TooManyExtensions { offset } => "x509-too-many-extensions" {
            "offset" => Unsigned(*offset as u128),
        },
        DuplicateExtension { offset } => "x509-duplicate-extension" {
            "offset" => Unsigned(*offset as u128),
        },
        UnknownCriticalExtension { offset } => "x509-unknown-critical-extension" {
            "offset" => Unsigned(*offset as u128),
        },
        InvalidString { offset } => "x509-invalid-string" {
            "offset" => Unsigned(*offset as u128),
        },
        UnsupportedString { offset } => "x509-unsupported-string" {
            "offset" => Unsigned(*offset as u128),
        },
        InvalidTime { offset } => "x509-invalid-time" {
            "offset" => Unsigned(*offset as u128),
        },
    }
}
