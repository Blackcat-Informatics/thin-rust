// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The certificate: its outer structure, the to-be-signed part, and the algorithms.

use crate::der::{
    BIT_STRING, Cursor, EXTENSIONS, Element, INTEGER, ISSUER_UNIQUE_ID, SEQUENCE,
    SUBJECT_UNIQUE_ID, VERSION,
};
use crate::error::CertificateError;
use crate::extensions::{self, BasicConstraints, Extensions, KeyUsage, SubjectAltNames};
use crate::name::Name;
use crate::statements::QcStatements;
use crate::time::Validity;

/// The most bytes that one certificate may have.
pub const MAX_CERTIFICATE_BYTES: usize = 16 * 1024;
/// The most bytes that a serial number may have, as RFC 5280 allows.
const MAX_SERIAL_BYTES: usize = 20;

// Object identifiers, as their DER content bytes.
/// ecdsa-with-SHA256, 1.2.840.10045.4.3.2.
const ECDSA_WITH_SHA256: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, 0x02];
/// ecdsa-with-SHA384, 1.2.840.10045.4.3.3.
const ECDSA_WITH_SHA384: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, 0x03];
/// ecdsa-with-SHA512, 1.2.840.10045.4.3.4.
const ECDSA_WITH_SHA512: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, 0x04];
/// id-ecPublicKey, 1.2.840.10045.2.1.
const EC_PUBLIC_KEY: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01];
/// secp256r1 (P-256), 1.2.840.10045.3.1.7.
const P256: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07];
/// secp384r1 (P-384), 1.3.132.0.34.
const P384: &[u8] = &[0x2b, 0x81, 0x04, 0x00, 0x22];
/// secp521r1 (P-521), 1.3.132.0.35.
const P521: &[u8] = &[0x2b, 0x81, 0x04, 0x00, 0x23];

/// The signature algorithm: ECDSA over the hash that its name gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SignatureAlgorithm {
    /// ecdsa-with-SHA256.
    EcdsaSha256,
    /// ecdsa-with-SHA384.
    EcdsaSha384,
    /// ecdsa-with-SHA512.
    EcdsaSha512,
}

/// The public key, as the uncompressed point on its curve, with the leading `0x04`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PublicKey<'a> {
    /// A point on P-256: 65 bytes.
    P256(&'a [u8]),
    /// A point on P-384: 97 bytes.
    P384(&'a [u8]),
    /// A point on P-521: 133 bytes.
    P521(&'a [u8]),
}

/// One certificate, read from its exact DER bytes.
///
/// Every accessor borrows from the input. The bytes of [`der`](Self::der) are the
/// input, and [`tbs`](Self::tbs) is the signed part, which a verifier hashes as it
/// stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Certificate<'a> {
    der: &'a [u8],
    tbs: &'a [u8],
    serial: &'a [u8],
    signature_algorithm: SignatureAlgorithm,
    issuer: Name<'a>,
    validity: Validity,
    subject: Name<'a>,
    public_key: PublicKey<'a>,
    signature: &'a [u8],
    extensions: Extensions<'a>,
}

impl<'a> Certificate<'a> {
    /// Read one certificate of `der`, which must hold exactly one.
    ///
    /// The reader accepts version 3 only, the ECDSA signature algorithms and the
    /// elliptic-curve public keys on P-256, P-384 and P-521. It refuses BER, indefinite
    /// lengths, non-minimal lengths and integers, trailing bytes, unique identifiers,
    /// names and times that RFC 5280 does not give, a repeated extension, a critical
    /// extension that it does not know, and more than
    /// [`MAX_EXTENSIONS`](crate::MAX_EXTENSIONS) extensions.
    ///
    /// # Errors
    ///
    /// The [`CertificateError`] of the first byte that is refused, in the order of the
    /// certificate.
    pub fn parse(der: &'a [u8]) -> Result<Self, CertificateError> {
        if der.len() > MAX_CERTIFICATE_BYTES {
            return Err(CertificateError::TooLong {
                length: der.len(),
                limit: MAX_CERTIFICATE_BYTES,
            });
        }
        let mut top = Cursor::new(der, 0);
        let certificate = top.expect(SEQUENCE)?;
        top.finish()?;

        let mut body = certificate.children();
        let tbs = body.expect(SEQUENCE)?;
        let outer_algorithm = body.expect(SEQUENCE)?;
        let signature_algorithm = signature_algorithm(outer_algorithm)?;
        let signature = bit_string(body.expect(BIT_STRING)?)?;
        body.finish()?;

        let mut fields = tbs.children();
        version(&mut fields)?;
        let serial = serial(fields.expect(INTEGER)?)?;
        let inner_algorithm = fields.expect(SEQUENCE)?;
        if inner_algorithm.whole != outer_algorithm.whole {
            return Err(CertificateError::AlgorithmMismatch {
                offset: inner_algorithm.offset,
            });
        }
        let issuer = Name::read(fields.expect(SEQUENCE)?)?;
        let validity = Validity::read(fields.expect(SEQUENCE)?)?;
        let subject = Name::read(fields.expect(SEQUENCE)?)?;
        let public_key = public_key(fields.expect(SEQUENCE)?)?;
        if matches!(
            fields.peek_tag(),
            Some(ISSUER_UNIQUE_ID | SUBJECT_UNIQUE_ID)
        ) {
            return Err(CertificateError::UnsupportedField {
                offset: fields.offset(),
            });
        }
        let mut extensions = Extensions::default();
        if fields.peek_tag() == Some(EXTENSIONS) {
            extensions = extensions::read(fields.expect(EXTENSIONS)?)?;
        }
        fields.finish()?;

        Ok(Self {
            der,
            tbs: tbs.whole,
            serial,
            signature_algorithm,
            issuer,
            validity,
            subject,
            public_key,
            signature,
            extensions,
        })
    }

    /// The exact bytes of the certificate, as the input gave them.
    #[must_use]
    pub const fn der(&self) -> &'a [u8] {
        self.der
    }

    /// The to-be-signed part, with its tag and length: the bytes that the signature
    /// covers.
    #[must_use]
    pub const fn tbs(&self) -> &'a [u8] {
        self.tbs
    }

    /// The content bytes of the serial number, which is minimal and not negative. Zero
    /// is accepted.
    #[must_use]
    pub const fn serial(&self) -> &'a [u8] {
        self.serial
    }

    /// The signature algorithm, which the certificate and its signed part both state.
    #[must_use]
    pub const fn signature_algorithm(&self) -> SignatureAlgorithm {
        self.signature_algorithm
    }

    /// The name of the issuer.
    #[must_use]
    pub const fn issuer(&self) -> Name<'a> {
        self.issuer
    }

    /// The period in which the certificate is valid.
    #[must_use]
    pub const fn validity(&self) -> Validity {
        self.validity
    }

    /// The name of the subject.
    #[must_use]
    pub const fn subject(&self) -> Name<'a> {
        self.subject
    }

    /// The public key of the subject.
    #[must_use]
    pub const fn public_key(&self) -> PublicKey<'a> {
        self.public_key
    }

    /// The signature value: the bytes of the bit string after its unused-bit count,
    /// which is zero.
    #[must_use]
    pub const fn signature(&self) -> &'a [u8] {
        self.signature
    }

    /// The `basicConstraints` extension, when the certificate has one.
    #[must_use]
    pub const fn basic_constraints(&self) -> Option<BasicConstraints> {
        self.extensions.basic_constraints
    }

    /// The `keyUsage` extension, when the certificate has one.
    #[must_use]
    pub const fn key_usage(&self) -> Option<KeyUsage> {
        self.extensions.key_usage
    }

    /// The `subjectAltName` extension, when the certificate has one.
    #[must_use]
    pub const fn subject_alt_names(&self) -> Option<SubjectAltNames<'a>> {
        self.extensions.subject_alt_names
    }

    /// The `qcStatements` extension, when the certificate has one. A certificate that
    /// marks it critical is refused.
    #[must_use]
    pub const fn qc_statements(&self) -> Option<QcStatements<'a>> {
        self.extensions.qc_statements
    }
}

/// The version must be the explicit `[0]` with the integer 2, which is version 3.
/// A certificate with no version is version 1 and is refused.
fn version(fields: &mut Cursor<'_>) -> Result<(), CertificateError> {
    if fields.peek_tag() != Some(VERSION) {
        return Err(CertificateError::UnsupportedVersion {
            offset: fields.offset(),
            version: 1,
        });
    }
    let explicit = fields.expect(VERSION)?;
    let mut inner = explicit.children();
    let number = inner.expect(INTEGER)?;
    inner.finish()?;
    let value = match number.content {
        [byte] if *byte <= 0x7f => *byte,
        _ => {
            return Err(CertificateError::Malformed {
                offset: number.content_offset,
            });
        }
    };
    if value == 2 {
        Ok(())
    } else {
        // The integer is one less than the version: 0 is version 1, and 3 is version 4.
        // The value is at most 0x7f, so adding one cannot overflow.
        Err(CertificateError::UnsupportedVersion {
            offset: number.offset,
            version: value + 1,
        })
    }
}

/// The serial number: not negative, minimal and at most 20 content bytes.
fn serial(element: Element<'_>) -> Result<&[u8], CertificateError> {
    let content = integer(element)?;
    if content[0] & 0x80 != 0 {
        return Err(CertificateError::NegativeSerial {
            offset: element.content_offset,
        });
    }
    if content.len() > MAX_SERIAL_BYTES {
        return Err(CertificateError::SerialTooLong {
            offset: element.content_offset,
            length: content.len(),
        });
    }
    Ok(content)
}

/// The content of an integer, which is nonempty and minimal in DER.
fn integer(element: Element<'_>) -> Result<&[u8], CertificateError> {
    let content = element.content;
    match content {
        [] => Err(CertificateError::Malformed {
            offset: element.content_offset,
        }),
        [first, second, ..]
            if (*first == 0 && *second & 0x80 == 0) || (*first == 0xff && *second & 0x80 != 0) =>
        {
            Err(CertificateError::NonMinimalInteger {
                offset: element.content_offset,
            })
        }
        _ => Ok(content),
    }
}

/// The signature algorithm. The name of an algorithm that is not ECDSA is refused
/// first: ECDSA has no parameters, which an RSA identifier's NULL would otherwise make
/// malformed.
fn signature_algorithm(element: Element<'_>) -> Result<SignatureAlgorithm, CertificateError> {
    let mut children = element.children();
    let identifier = children.identifier()?;
    let algorithm = match identifier.content {
        ECDSA_WITH_SHA256 => SignatureAlgorithm::EcdsaSha256,
        ECDSA_WITH_SHA384 => SignatureAlgorithm::EcdsaSha384,
        ECDSA_WITH_SHA512 => SignatureAlgorithm::EcdsaSha512,
        _ => {
            return Err(CertificateError::UnsupportedSignatureAlgorithm {
                offset: identifier.offset,
            });
        }
    };
    if !children.is_empty() {
        return Err(CertificateError::Malformed {
            offset: children.offset(),
        });
    }
    Ok(algorithm)
}

/// The content of a bit string with no unused bits.
fn bit_string(element: Element<'_>) -> Result<&[u8], CertificateError> {
    match element.content.split_first() {
        Some((0, bits)) => Ok(bits),
        _ => Err(CertificateError::UnusedBits {
            offset: element.content_offset,
        }),
    }
}

/// The public key: id-ecPublicKey on P-256, P-384 or P-521, with its uncompressed point.
fn public_key(element: Element<'_>) -> Result<PublicKey<'_>, CertificateError> {
    let mut children = element.children();
    let algorithm = children.expect(SEQUENCE)?;
    let key = children.expect(BIT_STRING)?;
    let bits = bit_string(key)?;
    // The point starts after the unused-bit count.
    let point = (bits, key.content_offset + 1);
    children.finish()?;

    let mut parameters = algorithm.children();
    let key_algorithm = parameters.identifier()?;
    if key_algorithm.content != EC_PUBLIC_KEY {
        return Err(CertificateError::UnsupportedPublicKey {
            offset: key_algorithm.offset,
        });
    }
    let curve = parameters.identifier()?;
    parameters.finish()?;

    let (bits, point_offset) = point;
    let shape = |length: usize| bits.len() == length && bits.first() == Some(&0x04);
    let malformed = CertificateError::Malformed {
        offset: point_offset,
    };
    match curve.content {
        P256 if shape(65) => Ok(PublicKey::P256(bits)),
        P384 if shape(97) => Ok(PublicKey::P384(bits)),
        P521 if shape(133) => Ok(PublicKey::P521(bits)),
        P256 | P384 | P521 => Err(malformed),
        _ => Err(CertificateError::UnsupportedCurve {
            offset: curve.offset,
        }),
    }
}
