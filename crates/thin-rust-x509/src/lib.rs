// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Strict reading of one DER-encoded X.509 certificate, and of a chain of them.
//!
//! [`Certificate::parse`] reads the exact bytes of one certificate and gives the parts
//! that a verifier needs, each as a slice of the input: the signed part, the serial
//! number, the signature value and the public key on P-256, P-384 or P-521. It also
//! gives the subject and the issuer as text, the validity period, and the
//! `basicConstraints`, `keyUsage`, `subjectAltName` and `qcStatements` extensions. The
//! signature algorithms are ECDSA with SHA-256, SHA-384 and SHA-512. Anything else is
//! refused with the variant that names it.
//!
//! The reader allocates nothing and contains no unsafe code. It builds for
//! `wasm32-unknown-unknown`. It refuses BER, indefinite lengths, non-minimal lengths
//! and integers, trailing bytes, certificates over [`MAX_CERTIFICATE_BYTES`] and
//! chains over [`MAX_CHAIN_CERTIFICATES`]. Its work grows with the bytes it reads. The
//! structure has a fixed depth, so no input makes the reader recurse. Each extension is
//! compared with the ones before it, and [`MAX_EXTENSIONS`] bounds that work.

#![forbid(unsafe_code)]
#![no_std]

mod certificate;
mod der;
mod error;
mod extensions;
mod name;
mod statements;
mod time;

pub use certificate::{Certificate, MAX_CERTIFICATE_BYTES, PublicKey, SignatureAlgorithm};
pub use error::{CertificateError, ChainError};
pub use extensions::{
    AltNames, BasicConstraints, GeneralName, KeyUsage, MAX_EXTENSIONS, SubjectAltNames,
};
pub use name::{Attribute, AttributeKind, Attributes, Name};
pub use statements::{
    QC_TYPE_PID, QC_TYPE_WALLET, QcStatement, QcStatementIter, QcStatements, QcTypeIter, QcTypes,
};
pub use time::{Time, Validity};

/// The most certificates that one chain may have.
pub const MAX_CHAIN_CERTIFICATES: usize = 8;

/// Reads a chain of certificates, each as [`Certificate::parse`] reads it, and gives
/// each one to `visit` with its position in the list.
///
/// A chain with more than [`MAX_CHAIN_CERTIFICATES`] certificates is refused before any
/// is read. The certificates before a refused one have been given to `visit`, so a
/// caller that acts on them must be able to take that back.
///
/// # Errors
///
/// [`ChainError::TooManyCertificates`] for a list over the limit, and
/// [`ChainError::Certificate`] with the position and refusal of the first certificate
/// that is refused.
pub fn read_chain<'a>(
    items: &[&'a [u8]],
    mut visit: impl FnMut(usize, Certificate<'a>),
) -> Result<(), ChainError> {
    if items.len() > MAX_CHAIN_CERTIFICATES {
        return Err(ChainError::TooManyCertificates {
            count: items.len(),
            limit: MAX_CHAIN_CERTIFICATES,
        });
    }
    for (index, &item) in items.iter().enumerate() {
        let certificate =
            Certificate::parse(item).map_err(|error| ChainError::Certificate { index, error })?;
        visit(index, certificate);
    }
    Ok(())
}

/// Compiles the examples of the README as documentation tests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeExamples;
