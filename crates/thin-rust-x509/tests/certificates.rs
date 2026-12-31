// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Certificates that the reader accepts, with the values that OpenSSL reports for them.

#![forbid(unsafe_code)]
#![expect(
    clippy::expect_used,
    reason = "a fixture that the reader refuses fails the test"
)]

use thin_rust_x509::{
    AttributeKind, Certificate, CertificateError, ChainError, GeneralName, MAX_CHAIN_CERTIFICATES,
    Name, PublicKey, QC_TYPE_PID, SignatureAlgorithm, Time, read_chain,
};

const P256: &[u8] = &include!("fixtures/p256.rs");
const P384: &[u8] = &include!("fixtures/p384.rs");
const P521: &[u8] = &include!("fixtures/p521.rs");
const AUTHORITY: &[u8] = &include!("fixtures/ca.rs");
const PID: &[u8] = &include!("fixtures/pid.rs");

/// The bytes of a hexadecimal string of an even length.
fn hex(text: &str) -> Vec<u8> {
    text.as_bytes()
        .chunks(2)
        .map(|pair| {
            let digits = core::str::from_utf8(pair).expect("hexadecimal fixture");
            u8::from_str_radix(digits, 16).expect("hexadecimal fixture")
        })
        .collect()
}

/// The first statement is `QcCompliance`, 0.4.0.1862.1.1, which has no information.
#[test]
fn a_pid_provider_certificate_declares_its_type() {
    let statements = Certificate::parse(PID)
        .expect("a certificate with statements")
        .qc_statements()
        .expect("the extension is present");
    let read = statements
        .iter()
        .map(|statement| {
            let statement = statement.expect("checked");
            let types = statement.types().map(|types| {
                types
                    .iter()
                    .collect::<Result<Vec<_>, _>>()
                    .expect("checked")
            });
            (statement.identifier(), statement.info(), types)
        })
        .collect::<Vec<_>>();
    let list = hex("3009060704008BEC4E0101");
    assert_eq!(
        read,
        [
            (hex("04008E460101").as_slice(), None, None),
            (
                hex("04008E460106").as_slice(),
                Some(list.as_slice()),
                Some(vec![QC_TYPE_PID])
            ),
        ]
    );
    let plain = Certificate::parse(P256).expect("P-256 certificate");
    assert_eq!(plain.qc_statements(), None);
}

#[test]
fn each_curve_gives_its_serial_key_and_signature_algorithm() {
    let p256 = Certificate::parse(P256).expect("P-256 certificate");
    assert_eq!(
        p256.serial(),
        hex("572F8E2ED95ED92B8B8C417E099CF825C2BA8A16")
    );
    assert_eq!(p256.signature_algorithm(), SignatureAlgorithm::EcdsaSha256);
    assert!(
        matches!(p256.public_key(), PublicKey::P256(point) if point.len() == 65 && point[0] == 4)
    );

    let p384 = Certificate::parse(P384).expect("P-384 certificate");
    assert_eq!(
        p384.serial(),
        hex("5992E1B99768168500370229FCBE43FE36E4C051")
    );
    assert_eq!(p384.signature_algorithm(), SignatureAlgorithm::EcdsaSha384);
    assert!(
        matches!(p384.public_key(), PublicKey::P384(point) if point.len() == 97 && point[0] == 4)
    );

    let p521 = Certificate::parse(P521).expect("P-521 certificate");
    assert_eq!(
        p521.serial(),
        hex("7932800B3060C2ED91C753E5C7021D0120537821")
    );
    assert_eq!(p521.signature_algorithm(), SignatureAlgorithm::EcdsaSha512);
    assert!(
        matches!(p521.public_key(), PublicKey::P521(point) if point.len() == 133 && point[0] == 4)
    );
}

/// INVARIANT: the certificate keeps its exact bytes, and its signed part and signature
/// are the OpenSSL values for the fixture. The signed part starts at byte 4, after the
/// outer SEQUENCE header, and the signature is the end of the certificate.
#[test]
fn the_signed_part_and_the_signature_are_the_openssl_bytes() {
    let p256 = Certificate::parse(P256).expect("P-256 certificate");
    assert_eq!(p256.der(), P256);
    assert_eq!(p256.tbs().len(), 412);
    assert_eq!(
        p256.tbs()[..16],
        hex("30820198a0030201020214572f8e2ed9")[..]
    );
    assert_eq!(
        p256.tbs()[396..],
        hex("300e0603551d0f0101ff040403020780")[..]
    );
    assert_eq!(
        p256.signature(),
        hex(
            "3045022100a811381df261d72ed0a7ce0867c214b5924f200e0fa37d251aa988985b0ce42b02206b7e87ee5c60f797338ead276d525e1cfc7ad53a200d1c38f130aef7512d3ef3"
        )
        .as_slice()
    );
    assert!(P256[4..].starts_with(p256.tbs()));
    assert!(P256.ends_with(p256.signature()));

    for (der, tbs_len) in [(P384, 441), (P521, 479)] {
        let certificate = Certificate::parse(der).expect("certificate");
        assert_eq!(certificate.der(), der);
        assert_eq!(certificate.tbs().len(), tbs_len);
        assert!(der[4..].starts_with(certificate.tbs()));
        assert!(der.ends_with(certificate.signature()));
    }
}

/// INVARIANT: the public key of each curve is the OpenSSL point, uncompressed.
#[test]
fn each_curve_gives_the_openssl_public_point() {
    let p256 = Certificate::parse(P256).expect("P-256 certificate");
    assert_eq!(
        p256.public_key(),
        PublicKey::P256(&hex(
            "04c337438932ff836087463c95c1be5248319f3ad6646aa52651d690654cc056472ee89987921e071c22d06d894772c1299b1a10581385560511ebe9cbaa59a0c6"
        ))
    );
    let p384 = Certificate::parse(P384).expect("P-384 certificate");
    assert_eq!(
        p384.public_key(),
        PublicKey::P384(&hex(
            "042394dace04b4bdf1e72073dfe645bebb9f6486e85bca6f4fc96a96d297c700ab9aa29033310b28a85db9b056dc258a8da86862e5ea7adfeaba8e68a263d641140c1079a2fa215f3b8d7b304b763a8c71b11b2f4e369a78e36aa489b48576398d"
        ))
    );
    let p521 = Certificate::parse(P521).expect("P-521 certificate");
    assert_eq!(
        p521.public_key(),
        PublicKey::P521(&hex(
            "040043e356aeb050d31949fd61cad353167f90d5359b9aeaa0feb3623a0ebc005ba5770b9325a37a8766e3c3b13755100a2973e5a153538ba96493a9a8869a5d880740003700e2b49367e5485aead61ca4155b1c10a0ff6c6c1c79957a339f49ed3924fad34a335a1080d2386e8baa9b38e751eccfb4ff53323d8f5247f7f8df47b880ff55"
        ))
    );
}

#[test]
fn an_rsa_certificate_is_refused_by_its_algorithm() {
    let refused = Certificate::parse(&include!("fixtures/rsa.rs"));
    assert!(matches!(
        refused,
        Err(CertificateError::UnsupportedSignatureAlgorithm { .. })
    ));
}

fn name(name: Name<'_>) -> Vec<(AttributeKind, &str)> {
    name.attributes()
        .map(|attribute| attribute.expect("a checked name"))
        .map(|attribute| (attribute.kind, attribute.text))
        .collect()
}

const fn fields(time: Time) -> (u16, u8, u8, u8, u8, u8) {
    (
        time.year(),
        time.month(),
        time.day(),
        time.hour(),
        time.minute(),
        time.second(),
    )
}

#[test]
fn a_leaf_gives_its_names_validity_and_extensions() {
    for der in [P256, P384, P521] {
        let leaf = Certificate::parse(der).expect("leaf");
        let expected = [
            (AttributeKind::CountryName, "CA"),
            (AttributeKind::OrganizationName, "Example Org"),
            (AttributeKind::OrganizationIdentifier, "VATCA-1"),
            (AttributeKind::CommonName, "leaf.example"),
        ];
        assert_eq!(name(leaf.subject()), expected);
        assert_eq!(name(leaf.issuer()), expected);

        let validity = leaf.validity();
        assert_eq!(fields(validity.not_before()), (2026, 12, 31, 0, 22, 40));
        assert_eq!(fields(validity.not_after()), (2027, 12, 31, 0, 22, 40));
        assert!(validity.not_before() < validity.not_after());

        let constraints = leaf.basic_constraints().expect("basicConstraints");
        assert!(!constraints.is_ca());
        assert_eq!(constraints.path_length(), None);
        let usage = leaf.key_usage().expect("keyUsage");
        assert!(usage.digital_signature());
        assert_eq!(usage.bits(), 1);
        let names = leaf.subject_alt_names().expect("subjectAltName");
        assert_eq!(
            names.iter().collect::<Vec<_>>(),
            [Ok(GeneralName::DnsName("leaf.example"))]
        );
    }
}

#[test]
fn an_authority_gives_its_path_length_and_usage() {
    let authority = Certificate::parse(AUTHORITY).expect("CA certificate");
    assert_eq!(
        name(authority.subject()),
        [
            (AttributeKind::CountryName, "CA"),
            (AttributeKind::OrganizationName, "Example Org"),
            (AttributeKind::CommonName, "Example Root"),
        ]
    );
    let constraints = authority.basic_constraints().expect("basicConstraints");
    assert!(constraints.is_ca());
    assert_eq!(constraints.path_length(), Some(1));
    let usage = authority.key_usage().expect("keyUsage");
    assert!(usage.key_cert_sign() && usage.crl_sign() && !usage.digital_signature());
    let names = authority.subject_alt_names().expect("subjectAltName");
    assert_eq!(
        names.iter().collect::<Vec<_>>(),
        [
            Ok(GeneralName::DnsName("ca.example")),
            Ok(GeneralName::Other { tag: 0x87 }),
        ]
    );
}

#[test]
fn a_chain_gives_each_certificate_with_its_position() {
    let mut read = Vec::new();
    let chain = [P256, AUTHORITY];
    assert_eq!(
        read_chain(&chain, |index, certificate| read
            .push((index, certificate.der()))),
        Ok(())
    );
    assert_eq!(read, [(0, P256), (1, AUTHORITY)]);
}

/// INVARIANT: a chain over the limit is refused before any certificate is read, and a
/// refused certificate is named by its position.
#[test]
fn a_chain_is_refused_at_its_limit_or_at_the_position_of_a_certificate() {
    let mut read = 0;
    let full = [P256; MAX_CHAIN_CERTIFICATES];
    assert_eq!(read_chain(&full, |_, _| read += 1), Ok(()));
    assert_eq!(read, MAX_CHAIN_CERTIFICATES);

    read = 0;
    let over = [P256; MAX_CHAIN_CERTIFICATES + 1];
    assert_eq!(
        read_chain(&over, |_, _| read += 1),
        Err(ChainError::TooManyCertificates {
            count: MAX_CHAIN_CERTIFICATES + 1,
            limit: MAX_CHAIN_CERTIFICATES,
        })
    );
    assert_eq!(read, 0);

    assert_eq!(
        read_chain(&[P256, &P384[..1], P521], |_, _| read += 1),
        Err(ChainError::Certificate {
            index: 1,
            error: CertificateError::Truncated { offset: 0 },
        })
    );
    assert_eq!(read, 1);
}
