// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The signature of a certificate verifies under the key of its issuer, with
//! the parts that this crate hands out and no other reading of the bytes.

#![forbid(unsafe_code)]

use thin_rust_ecdsa::{KeyError, VerifyError, p384, p521};
use thin_rust_x509::{Certificate, PublicKey, SignatureAlgorithm};

const P384: &[u8] = &include!("fixtures/p384.rs");
const P521: &[u8] = &include!("fixtures/p521.rs");

/// Why a certificate does not verify under a key.
#[derive(Debug, PartialEq, Eq)]
enum Refusal {
    /// The point of the issuer is no key of its curve.
    Key(KeyError),
    /// The signature is not one of the issuer on the signed bytes.
    Signature(VerifyError),
    /// No fixture has this pair of an algorithm and a key.
    Unsupported,
}

/// Verifies `certificate` under the key of `issuer`, for the two algorithms
/// that the fixtures use.
fn verify(certificate: &Certificate<'_>, issuer: &Certificate<'_>) -> Result<(), Refusal> {
    match (certificate.signature_algorithm(), issuer.public_key()) {
        (SignatureAlgorithm::EcdsaSha384, PublicKey::P384(point)) => {
            let key = p384::VerifyingKey::from_uncompressed(point).map_err(Refusal::Key)?;
            p384::Signature::from_der(certificate.signature())
                .and_then(|signature| key.verify(certificate.tbs(), &signature))
                .map_err(Refusal::Signature)
        }
        (SignatureAlgorithm::EcdsaSha512, PublicKey::P521(point)) => {
            let key = p521::VerifyingKey::from_uncompressed(point).map_err(Refusal::Key)?;
            p521::Signature::from_der(certificate.signature())
                .and_then(|signature| key.verify(certificate.tbs(), &signature))
                .map_err(Refusal::Signature)
        }
        _ => Err(Refusal::Unsupported),
    }
}

#[test]
fn a_certificate_verifies_under_the_key_of_its_issuer() {
    for der in [P384, P521] {
        // Each fixture is its own issuer: its key made its signature.
        let certificate = Certificate::parse(der).expect("a certificate");
        assert_eq!(verify(&certificate, &certificate), Ok(()));

        // One changed byte of the signed part is another message. The byte
        // is in the point of the key, which this crate does not check, so
        // the certificate is still read.
        let (PublicKey::P384(point) | PublicKey::P521(point)) = certificate.public_key() else {
            panic!("a fixture of another curve");
        };
        let at = der
            .windows(point.len())
            .position(|window| window == point)
            .expect("the point is in the certificate");
        let mut changed = der.to_vec();
        changed[at + 1] ^= 1;
        let other = Certificate::parse(&changed).expect("a certificate");
        assert_ne!(other.tbs(), certificate.tbs());
        assert_eq!(
            verify(&other, &certificate),
            Err(Refusal::Signature(VerifyError::Mismatch))
        );
    }
}
