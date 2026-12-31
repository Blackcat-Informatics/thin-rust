// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Each refusal, from a change of one byte of a certificate whose offset the test knows.

#![forbid(unsafe_code)]
#![expect(
    clippy::expect_used,
    reason = "a fixture that the reader refuses fails the test"
)]

use thin_rust_x509::{Certificate, CertificateError, MAX_CERTIFICATE_BYTES};

const P256: &[u8] = &include!("fixtures/p256.rs");

/// The refusal of a certificate, or nothing when the reader accepts it.
fn refusal(der: &[u8]) -> Option<CertificateError> {
    Certificate::parse(der).err()
}

/// The offset of the first occurrence of `needle`.
fn find(haystack: &[u8], needle: &[u8]) -> usize {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
        .expect("the fixture holds the pattern")
}

/// A copy of the P-256 certificate, changed at `at`.
fn changed(at: usize, to: &[u8]) -> Vec<u8> {
    let mut der = P256.to_vec();
    der[at..at + to.len()].copy_from_slice(to);
    der
}

#[test]
fn bytes_after_the_certificate_are_refused() {
    let mut der = P256.to_vec();
    der.push(0);
    assert_eq!(
        refusal(&der),
        Some(CertificateError::Trailing { offset: P256.len() })
    );
}

#[test]
fn an_indefinite_length_is_refused_as_not_der() {
    assert_eq!(
        refusal(&changed(1, &[0x80])),
        Some(CertificateError::Malformed { offset: 1 })
    );
}

#[test]
fn a_long_length_with_a_leading_zero_is_refused() {
    // The outer length is 0x82 0x01 0xf2; a zero first byte is not minimal.
    assert_eq!(
        refusal(&changed(2, &[0x00])),
        Some(CertificateError::Malformed { offset: 2 })
    );
}

#[test]
fn a_length_past_the_input_is_truncated() {
    assert_eq!(
        refusal(&P256[..100]),
        Some(CertificateError::Truncated { offset: 0 })
    );
}

#[test]
fn the_size_limit_accepts_its_value_and_refuses_the_next_byte() {
    let at_limit = vec![0x30; MAX_CERTIFICATE_BYTES];
    assert!(!matches!(
        refusal(&at_limit),
        Some(CertificateError::TooLong { .. })
    ));
    let over = vec![0x30; MAX_CERTIFICATE_BYTES + 1];
    assert_eq!(
        refusal(&over),
        Some(CertificateError::TooLong {
            length: MAX_CERTIFICATE_BYTES + 1,
            limit: MAX_CERTIFICATE_BYTES,
        })
    );
}

/// INVARIANT: a refused version is reported as the version the certificate states, which
/// is one more than the integer it encodes.
#[test]
fn a_version_other_than_three_is_refused_with_its_number() {
    let at = find(P256, &[0xa0, 0x03, 0x02, 0x01, 0x02]);
    assert_eq!(
        refusal(&changed(at + 4, &[0x03])),
        Some(CertificateError::UnsupportedVersion {
            offset: at + 2,
            version: 4,
        })
    );
    assert_eq!(
        refusal(&changed(at + 4, &[0x01])),
        Some(CertificateError::UnsupportedVersion {
            offset: at + 2,
            version: 2,
        })
    );
}

#[test]
fn a_negative_serial_number_is_refused_at_its_content() {
    let at = find(P256, &[0xa0, 0x03, 0x02, 0x01, 0x02, 0x02, 0x14]) + 7;
    assert_eq!(
        refusal(&changed(at, &[0xd7])),
        Some(CertificateError::NegativeSerial { offset: at })
    );
}

#[test]
fn a_serial_number_with_a_superfluous_leading_byte_is_refused() {
    let at = find(P256, &[0xa0, 0x03, 0x02, 0x01, 0x02, 0x02, 0x14]) + 7;
    // A zero before a byte below 0x80 is not minimal.
    assert_eq!(
        refusal(&changed(at, &[0x00])),
        Some(CertificateError::NonMinimalInteger { offset: at })
    );
}

#[test]
fn unused_bits_in_the_signature_are_refused() {
    let signature = Certificate::parse(P256)
        .expect("P-256 certificate")
        .signature()
        .len();
    // The bit string is the last element: its tag, its one-byte length and its unused count.
    let tag = P256.len() - signature - 3;
    assert_eq!(P256[tag], 0x03);
    assert_eq!(
        refusal(&changed(tag + 2, &[0x01])),
        Some(CertificateError::UnusedBits { offset: tag + 2 })
    );
}

#[test]
fn an_inner_algorithm_that_differs_from_the_outer_one_is_refused() {
    // The to-be-signed part comes first, so its first match is the inner algorithm.
    let at = find(
        P256,
        &[
            0x30, 0x0a, 0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, 0x02,
        ],
    );
    assert_eq!(
        refusal(&changed(at + 11, &[0x03])),
        Some(CertificateError::AlgorithmMismatch { offset: at })
    );
}

#[test]
fn a_critical_extension_that_is_not_known_is_refused_at_its_identifier() {
    // Change the identifier of basicConstraints, which is critical, to 2.5.29.20.
    let at = find(P256, &[0x06, 0x03, 0x55, 0x1d, 0x13]);
    assert_eq!(
        refusal(&changed(at + 4, &[0x14])),
        Some(CertificateError::UnknownCriticalExtension { offset: at })
    );
}

#[test]
fn a_repeated_extension_is_refused() {
    // keyUsage comes after basicConstraints. Renamed to basicConstraints, it repeats it.
    let at = find(P256, &[0x06, 0x03, 0x55, 0x1d, 0x0f]);
    assert_eq!(
        refusal(&changed(at + 4, &[0x13])),
        Some(CertificateError::DuplicateExtension { offset: at - 2 })
    );
}

/// INVARIANT: every input gives a certificate or a refusal inside the input, and a
/// certificate that is accepted keeps the bytes of the input.
#[test]
fn every_prefix_and_every_change_of_one_byte_is_read_or_refused() {
    for length in 0..P256.len() {
        let refused = refusal(&P256[..length]).expect("a prefix is not a certificate");
        assert!(refused.offset() <= length);
    }
    let mut der = P256.to_vec();
    for at in 0..der.len() {
        let original = der[at];
        for byte in 0..=u8::MAX {
            der[at] = byte;
            match Certificate::parse(&der) {
                Ok(certificate) => {
                    assert_eq!(certificate.der(), der);
                    assert!(certificate.subject().attributes().all(|name| name.is_ok()));
                    assert!(certificate.issuer().attributes().all(|name| name.is_ok()));
                }
                Err(refused) => assert!(refused.offset() <= der.len()),
            }
        }
        der[at] = original;
    }
}
