// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Read a chain of two certificates, take from the first what a verifier needs, check the
//! role that a third one declares, and observe two refusals with their offsets.

#![forbid(unsafe_code)]

use thin_rust_x509::{
    AttributeKind, Certificate, CertificateError, GeneralName, PublicKey, QC_TYPE_PID,
    QC_TYPE_WALLET, SignatureAlgorithm, read_chain,
};

const LEAF: &[u8] = &include!("../tests/fixtures/p256.rs");
const AUTHORITY: &[u8] = &include!("../tests/fixtures/ca.rs");
const PID: &[u8] = &include!("../tests/fixtures/pid.rs");

/// Whether a certificate declares the type `wanted` in its `QcType` statement.
fn declares(certificate: &Certificate<'_>, wanted: &[u8]) -> Result<bool, CertificateError> {
    let Some(statements) = certificate.qc_statements() else {
        return Ok(false);
    };
    for statement in &statements {
        let Some(types) = statement?.types() else {
            continue;
        };
        for declared in &types {
            if declared? == wanted {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

fn main() {
    let mut authorities = [false; 2];
    let read = read_chain(&[LEAF, AUTHORITY], |index, certificate| {
        authorities[index] = certificate
            .basic_constraints()
            .is_some_and(|constraints| constraints.is_ca());
    });
    assert_eq!(read, Ok(()));
    assert_eq!(authorities, [false, true]);

    let Ok(leaf) = Certificate::parse(LEAF) else {
        unreachable!("the leaf is a strict certificate")
    };
    assert_eq!(leaf.der(), LEAF);
    assert_eq!(leaf.signature_algorithm(), SignatureAlgorithm::EcdsaSha256);
    assert!(matches!(leaf.public_key(), PublicKey::P256(point) if point.len() == 65));
    assert!(
        leaf.key_usage()
            .is_some_and(|usage| usage.digital_signature())
    );
    assert_eq!(leaf.validity().not_after().year(), 2027);

    let mut organization = None;
    for attribute in leaf.subject().attributes() {
        let Ok(attribute) = attribute else {
            unreachable!("a parsed certificate has checked names")
        };
        if attribute.kind == AttributeKind::OrganizationName {
            organization = Some(attribute.text);
        }
    }
    assert_eq!(organization, Some("Example Org"));
    let Some(names) = leaf.subject_alt_names() else {
        unreachable!("the leaf has names")
    };
    assert_eq!(
        names.iter().next(),
        Some(Ok(GeneralName::DnsName("leaf.example")))
    );

    let Ok(provider) = Certificate::parse(PID) else {
        unreachable!("the provider's certificate is strict")
    };
    assert_eq!(declares(&provider, QC_TYPE_PID), Ok(true));
    assert_eq!(declares(&provider, QC_TYPE_WALLET), Ok(false));
    assert_eq!(declares(&leaf, QC_TYPE_PID), Ok(false));

    let mut changed = [0; LEAF.len() + 1];
    changed[..LEAF.len()].copy_from_slice(LEAF);
    assert_eq!(
        Certificate::parse(&changed),
        Err(CertificateError::Trailing { offset: LEAF.len() })
    );
    // The indefinite form of a length is BER.
    changed[1] = 0x80;
    assert_eq!(
        Certificate::parse(&changed[..LEAF.len()]),
        Err(CertificateError::Malformed { offset: 1 })
    );
}
