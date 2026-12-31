// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Certificates built from parts: the P-256 fixture with one part replaced. Each refusal
//! is checked with the offset of the bytes that cause it.

#![forbid(unsafe_code)]
#![expect(
    clippy::expect_used,
    reason = "a certificate that the reader should accept fails the test"
)]

use thin_rust_x509::{Certificate, CertificateError, GeneralName, MAX_EXTENSIONS, QC_TYPE_WALLET};

const P256: &[u8] = &include!("fixtures/p256.rs");

const BASIC_CONSTRAINTS: u8 = 0x13;
const KEY_USAGE: u8 = 0x0f;
const SUBJECT_ALT_NAME: u8 = 0x11;

/// The encoding of an element.
fn tlv(tag: u8, content: &[u8]) -> Vec<u8> {
    let length = u16::try_from(content.len()).expect("a short test element");
    let [high, low] = length.to_be_bytes();
    let mut der = match length {
        0..0x80 => vec![tag, low],
        0x80..0x100 => vec![tag, 0x81, low],
        _ => vec![tag, 0x82, high, low],
    };
    der.extend_from_slice(content);
    der
}

/// The encodings of the parts of a certificate, in order.
#[derive(Clone)]
struct Parts {
    version: Vec<u8>,
    serial: Vec<u8>,
    inner_algorithm: Vec<u8>,
    issuer: Vec<u8>,
    validity: Vec<u8>,
    subject: Vec<u8>,
    public_key: Vec<u8>,
    extensions: Vec<u8>,
    outer_algorithm: Vec<u8>,
    signature: Vec<u8>,
}

/// The parts of the P-256 fixture, at the offsets that `openssl asn1parse` reports.
fn parts() -> Parts {
    let part = |from: usize, to: usize| P256[from..to].to_vec();
    Parts {
        version: part(8, 13),
        serial: part(13, 35),
        inner_algorithm: part(35, 47),
        issuer: part(47, 125),
        validity: part(125, 157),
        subject: part(157, 235),
        public_key: part(235, 326),
        extensions: part(326, 416),
        outer_algorithm: part(416, 428),
        signature: part(428, 502),
    }
}

impl Parts {
    fn build(&self) -> Vec<u8> {
        let signed = tlv(
            0x30,
            &[
                self.version.as_slice(),
                &self.serial,
                &self.inner_algorithm,
                &self.issuer,
                &self.validity,
                &self.subject,
                &self.public_key,
                &self.extensions,
            ]
            .concat(),
        );
        tlv(
            0x30,
            &[signed.as_slice(), &self.outer_algorithm, &self.signature].concat(),
        )
    }

    /// Checks that the certificate is refused with the error that `expected` gives for
    /// the offset `delta` bytes into the only occurrence of `marker`.
    #[track_caller]
    fn refused(
        &self,
        marker: &[u8],
        delta: usize,
        expected: impl FnOnce(usize) -> CertificateError,
    ) {
        let der = self.build();
        let mut found = der
            .windows(marker.len())
            .enumerate()
            .filter(|(_, window)| *window == marker)
            .map(|(at, _)| at);
        let at = found.next().expect("the marker is in the certificate");
        assert_eq!(found.next(), None, "the marker is there once");
        assert_eq!(Certificate::parse(&der).err(), Some(expected(at + delta)));
    }
}

/// An extension of the arc 2.5.29, with the bytes of `critical` before its value.
fn extension(identifier: u8, critical: &[u8], value: &[u8]) -> Vec<u8> {
    let mut content = tlv(0x06, &[0x55, 0x1d, identifier]);
    content.extend_from_slice(critical);
    content.extend(tlv(0x04, value));
    tlv(0x30, &content)
}

/// A certificate with one `qcStatements` extension, 1.3.6.1.5.5.7.1.3.
fn with_statements(critical: &[u8], value: &[u8]) -> Parts {
    let mut content = tlv(0x06, &[0x2b, 0x06, 0x01, 0x05, 0x05, 0x07, 0x01, 0x03]);
    content.extend_from_slice(critical);
    content.extend(tlv(0x04, value));
    with_extensions(&[tlv(0x30, &content)])
}

/// A statement with the identifier 0.4.0.1862.1.`number`.
fn statement(number: u8, info: &[u8]) -> Vec<u8> {
    let mut content = tlv(0x06, &[0x04, 0x00, 0x8e, 0x46, 0x01, number]);
    content.extend_from_slice(info);
    tlv(0x30, &content)
}

fn with_extensions(list: &[Vec<u8>]) -> Parts {
    Parts {
        extensions: tlv(0xa3, &tlv(0x30, &list.concat())),
        ..parts()
    }
}

/// A certificate with one extension that is not critical.
fn with_value(identifier: u8, value: &[u8]) -> Parts {
    with_extensions(&[extension(identifier, &[], value)])
}

/// A certificate with a subject of one set, of the attributes in `attributes`.
fn with_subject(attributes: &[Vec<u8>]) -> Parts {
    Parts {
        subject: tlv(0x30, &tlv(0x31, &attributes.concat())),
        ..parts()
    }
}

/// An attribute of the arc 2.5.4.
fn attribute(identifier: u8, value: &[u8]) -> Vec<u8> {
    let mut content = tlv(0x06, &[0x55, 0x04, identifier]);
    content.extend_from_slice(value);
    tlv(0x30, &content)
}

/// A certificate that is valid from the time in `element` to the end of the fixture.
fn with_not_before(element: &[u8]) -> Parts {
    let mut content = element.to_vec();
    content.extend_from_slice(&P256[142..157]);
    Parts {
        validity: tlv(0x30, &content),
        ..parts()
    }
}

fn with_public_key(identifier: &[u8], parameters: &[u8], point: &[u8]) -> Parts {
    let mut algorithm = tlv(0x06, identifier);
    algorithm.extend_from_slice(parameters);
    let mut content = tlv(0x30, &algorithm);
    content.extend(tlv(0x03, point));
    Parts {
        public_key: tlv(0x30, &content),
        ..parts()
    }
}

fn malformed(offset: usize) -> CertificateError {
    CertificateError::Malformed { offset }
}

#[test]
fn the_parts_of_the_fixture_build_the_fixture() {
    assert_eq!(parts().build(), P256);
}

#[test]
fn a_missing_or_wide_version_is_refused() {
    let mut changed = parts();
    changed.version.clear();
    let serial = changed.serial.clone();
    changed.refused(&serial, 0, |offset| CertificateError::UnsupportedVersion {
        offset,
        version: 1,
    });
    let wide = [0xa0, 0x04, 0x02, 0x02, 0x00, 0x02];
    changed.version = wide.to_vec();
    changed.refused(&wide, 4, malformed);
}

#[test]
fn a_serial_number_has_from_1_to_20_bytes() {
    let mut changed = parts();
    changed.serial = tlv(0x02, &[0x7a; 20]);
    let der = changed.build();
    let serial = Certificate::parse(&der).expect("20 bytes").serial();
    assert_eq!(serial, [0x7a; 20]);
    changed.serial = tlv(0x02, &[0x7a; 21]);
    let marker = changed.serial.clone();
    changed.refused(&marker, 2, |offset| CertificateError::SerialTooLong {
        offset,
        length: 21,
    });
    changed.serial = tlv(0x02, &[]);
    changed.refused(&[0x02, 0x00, 0x30, 0x0a], 2, malformed);
}

#[test]
fn parameters_after_an_ecdsa_algorithm_are_refused() {
    let mut algorithm = P256[37..47].to_vec();
    algorithm.extend([0x05, 0x00]);
    let changed = Parts {
        outer_algorithm: tlv(0x30, &algorithm),
        ..parts()
    };
    changed.refused(&algorithm, 10, malformed);
}

#[test]
fn encodings_that_are_ber_only_are_refused() {
    let mut changed = parts();
    // A length below 128 in the long form.
    changed.serial = vec![0x02, 0x81, 0x01, 0x05];
    changed.refused(&[0x02, 0x81, 0x01, 0x05], 2, malformed);
    // A length of five bytes.
    changed.serial = vec![0x02, 0x85, 0x01, 0x01, 0x01, 0x01, 0x01];
    changed.refused(&[0x02, 0x85, 0x01, 0x01], 1, malformed);
    // A tag in the high form.
    changed.serial = vec![0x1f, 0x02, 0x01, 0x05];
    changed.refused(&[0x1f, 0x02, 0x01, 0x05], 0, malformed);
}

#[test]
fn a_length_past_its_container_is_refused() {
    let mut changed = parts();
    changed.version = vec![0xa0, 0x03, 0x02, 0x02, 0x02];
    changed.refused(&[0xa0, 0x03, 0x02, 0x02, 0x02], 2, |offset| {
        CertificateError::Truncated { offset }
    });
}

#[test]
fn an_element_of_another_type_is_refused_with_both_tags() {
    let mut changed = parts();
    changed.serial = vec![0x04, 0x01, 0x05];
    changed.refused(&[0x04, 0x01, 0x05, 0x30], 0, |offset| {
        CertificateError::UnexpectedTag {
            offset,
            expected: 0x02,
            found: 0x04,
        }
    });
}

#[test]
fn a_public_key_of_another_algorithm_curve_or_form_is_refused() {
    const EC: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01];
    const RSA: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x01];
    let curve = &P256[248..258];
    let point = &P256[260..326];

    with_public_key(RSA, &[0x05, 0x00], point).refused(&tlv(0x06, RSA), 0, |offset| {
        CertificateError::UnsupportedPublicKey { offset }
    });
    // secp256k1, 1.3.132.0.10.
    let koblitz = tlv(0x06, &[0x2b, 0x81, 0x04, 0x00, 0x0a]);
    with_public_key(EC, &koblitz, point).refused(&koblitz, 0, |offset| {
        CertificateError::UnsupportedCurve { offset }
    });
    // The compressed form, a point of another length and an unused bit.
    let mut compressed = point[..34].to_vec();
    compressed[1] = 0x02;
    with_public_key(EC, curve, &compressed).refused(&compressed, 1, malformed);
    let short = &point[..65];
    with_public_key(EC, curve, short).refused(short, 1, malformed);
    let mut unused = point.to_vec();
    unused[0] = 1;
    with_public_key(EC, curve, &unused)
        .refused(&unused, 0, |offset| CertificateError::UnusedBits { offset });
}

#[test]
fn a_unique_identifier_is_refused() {
    for tag in [0x81, 0x82] {
        let mut changed = parts();
        let unique = [tag, 0x03, 0x00, 0xaa, 0xbb];
        changed.extensions.splice(0..0, unique);
        changed.refused(&unique, 0, |offset| CertificateError::UnsupportedField {
            offset,
        });
    }
}

#[test]
fn names_give_their_text_and_skip_other_attributes() {
    // Two attributes in one set, in the order of DER, and one that the reader skips.
    let changed = with_subject(&[
        attribute(0x03, &tlv(0x16, b"a@b")),
        attribute(0x07, &tlv(0x0c, b"Oslo")),
        attribute(0x0a, &tlv(0x0c, "Blåbær".as_bytes())),
    ]);
    let der = changed.build();
    let texts = Certificate::parse(&der)
        .expect("a name of one set")
        .subject()
        .attributes()
        .map(|attribute| attribute.expect("checked").text)
        .collect::<Vec<_>>();
    assert_eq!(texts, ["a@b", "Blåbær"]);
}

#[test]
fn a_string_outside_its_type_is_refused() {
    let invalid = |offset| CertificateError::InvalidString { offset };
    for value in [
        tlv(0x0c, &[b'a', 0xff]),
        tlv(0x16, "é".as_bytes()),
        tlv(0x13, b"a*b"),
    ] {
        with_subject(&[attribute(0x03, &value)]).refused(&value, 2, invalid);
    }
    // A TeletexString and a BMPString.
    for value in [tlv(0x14, b"xyz"), tlv(0x1e, &[0, b'x'])] {
        with_subject(&[attribute(0x03, &value)]).refused(&value, 0, |offset| {
            CertificateError::UnsupportedString { offset }
        });
    }
}

#[test]
fn a_name_that_is_not_der_is_refused() {
    let subject = tlv(0x30, &tlv(0x31, &[]));
    let changed = Parts {
        subject: subject.clone(),
        ..parts()
    };
    changed.refused(&subject, 4, malformed);

    let (first, second) = (
        attribute(0x0a, &tlv(0x0c, b"xyz")),
        attribute(0x03, &tlv(0x0c, b"xyz")),
    );
    let marker = second.clone();
    with_subject(&[first, second]).refused(&marker, 0, malformed);
}

/// INVARIANT: an identifier that the reader does not know is still checked as DER.
#[test]
fn an_identifier_that_is_not_der_is_refused() {
    let cases: [(&[u8], usize); 3] = [(&[], 2), (&[0x55, 0x80, 0x01], 3), (&[0x55, 0x84], 2)];
    for (identifier, delta) in cases {
        let mut content = tlv(0x06, identifier);
        content.extend(tlv(0x04, b"value"));
        let marker = content.clone();
        with_extensions(&[tlv(0x30, &content)]).refused(&marker, delta, malformed);
    }
}

#[test]
fn times_cover_both_forms_and_the_calendar() {
    type Case<'a> = (u8, &'a [u8], (u16, u8, u8));
    let accepted: [Case<'_>; 5] = [
        (0x17, b"500101000000Z", (1950, 1, 1)),
        (0x17, b"491231235959Z", (2049, 12, 31)),
        (0x17, b"000229120000Z", (2000, 2, 29)),
        (0x18, b"20500101000000Z", (2050, 1, 1)),
        (0x18, b"99991231235959Z", (9999, 12, 31)),
    ];
    for (tag, text, expected) in accepted {
        let der = with_not_before(&tlv(tag, text)).build();
        let time = Certificate::parse(&der)
            .expect("a time of RFC 5280")
            .validity()
            .not_before();
        assert_eq!((time.year(), time.month(), time.day()), expected);
    }

    let refused: [(u8, &[u8]); 12] = [
        (0x17, b"261301000000Z"),
        (0x17, b"260001000000Z"),
        (0x17, b"260229000000Z"),
        (0x17, b"260100000000Z"),
        (0x17, b"260101240000Z"),
        (0x17, b"260101006000Z"),
        (0x17, b"260101000060Z"),
        (0x17, b"2601010000Z"),
        (0x17, b"260101000000+0000"),
        (0x17, b"26010100000aZ"),
        (0x18, b"20491231235959Z"),
        (0x18, b"21000229000000Z"),
    ];
    for (tag, text) in refused {
        let element = tlv(tag, text);
        with_not_before(&element).refused(&element, 2, |offset| CertificateError::InvalidTime {
            offset,
        });
    }
    let number = [0x02, 0x01, 0x05, 0x17];
    with_not_before(&number[..3]).refused(&number, 0, |offset| CertificateError::UnexpectedTag {
        offset,
        expected: 0x17,
        found: 0x02,
    });
}

#[test]
fn basic_constraints_give_the_path_length_of_a_ca() {
    let cases: [(&[u8], bool, Option<u32>); 5] = [
        (&[0x30, 0x00], false, None),
        (&[0x30, 0x03, 0x01, 0x01, 0xff], true, None),
        (
            &[0x30, 0x06, 0x01, 0x01, 0xff, 0x02, 0x01, 0x00],
            true,
            Some(0),
        ),
        (
            &[0x30, 0x07, 0x01, 0x01, 0xff, 0x02, 0x02, 0x00, 0x80],
            true,
            Some(128),
        ),
        (
            &[
                0x30, 0x0a, 0x01, 0x01, 0xff, 0x02, 0x05, 0x00, 0xff, 0xff, 0xff, 0xff,
            ],
            true,
            Some(u32::MAX),
        ),
    ];
    for (value, is_ca, path_length) in cases {
        let der = with_value(BASIC_CONSTRAINTS, value).build();
        let constraints = Certificate::parse(&der)
            .expect("basicConstraints")
            .basic_constraints()
            .expect("the extension is present");
        assert_eq!(constraints.is_ca(), is_ca);
        assert_eq!(constraints.path_length(), path_length);
    }

    // A path length without a CA, a negative one, one that is not minimal and one of 33
    // bits, then bytes after the sequence.
    let cases: [(&[u8], usize); 4] = [
        (&[0x30, 0x03, 0x02, 0x01, 0x00], 2),
        (&[0x30, 0x06, 0x01, 0x01, 0xff, 0x02, 0x01, 0x80], 7),
        (&[0x30, 0x07, 0x01, 0x01, 0xff, 0x02, 0x02, 0x00, 0x01], 7),
        (
            &[
                0x30, 0x0a, 0x01, 0x01, 0xff, 0x02, 0x05, 0x01, 0x00, 0x00, 0x00, 0x00,
            ],
            7,
        ),
    ];
    for (value, delta) in cases {
        with_value(BASIC_CONSTRAINTS, value).refused(value, delta, malformed);
    }
    let value = [0x30, 0x00, 0x05, 0x00];
    with_value(BASIC_CONSTRAINTS, &value)
        .refused(&value, 2, |offset| CertificateError::Trailing { offset });
}

/// INVARIANT: DER writes TRUE as `0xff` and omits a FALSE that is the default, both for
/// the critical flag and for the CA flag.
#[test]
fn a_boolean_that_is_not_der_is_refused() {
    let invalid = |offset| CertificateError::InvalidBoolean { offset };
    for byte in [0x00, 0x01] {
        let flag = [0x01, 0x01, byte];
        with_extensions(&[extension(0x25, &flag, &[0x30, 0x00])]).refused(
            &[0x25, 0x01, 0x01, byte],
            3,
            invalid,
        );
        let value = [0x30, 0x03, 0x01, 0x01, byte];
        with_value(BASIC_CONSTRAINTS, &value).refused(&value, 4, invalid);
    }
}

#[test]
fn key_usage_gives_the_bits_of_rfc_5280() {
    let read = |value: &[u8]| {
        let der = with_value(KEY_USAGE, value).build();
        Certificate::parse(&der)
            .expect("keyUsage")
            .key_usage()
            .expect("the extension is present")
    };
    let authority = read(&[0x03, 0x02, 0x01, 0x06]);
    assert!(authority.key_cert_sign() && authority.crl_sign());
    assert_eq!(authority.bits(), 0b110_0000);
    let agreement = read(&[0x03, 0x03, 0x07, 0x08, 0x80]);
    assert!(agreement.key_agreement() && agreement.decipher_only());
    assert_eq!(agreement.bits(), 0b1_0001_0000);

    // No bit, trailing zero bits that are not counted as unused, a zero last byte, a
    // count over seven, and three bytes.
    let cases: [&[u8]; 5] = [
        &[0x03, 0x01, 0x00],
        &[0x03, 0x02, 0x00, 0x80],
        &[0x03, 0x03, 0x00, 0x80, 0x00],
        &[0x03, 0x02, 0x08, 0x80],
        &[0x03, 0x04, 0x07, 0x80, 0x80, 0x80],
    ];
    for value in cases {
        with_value(KEY_USAGE, value).refused(value, 2, malformed);
    }
}

#[test]
fn alternative_names_give_dns_names_and_the_tags_of_others() {
    // An otherName is constructed (0xa0), and an iPAddress is primitive (0x87).
    let names = [
        tlv(0x82, b"a.example"),
        tlv(0x87, &[192, 0, 2, 1]),
        tlv(0xa0, &[0x06, 0x01, 0x2a]),
        tlv(0x82, b"b.example"),
    ];
    let der = with_value(SUBJECT_ALT_NAME, &tlv(0x30, &names.concat())).build();
    let read = Certificate::parse(&der)
        .expect("subjectAltName")
        .subject_alt_names()
        .expect("the extension is present")
        .into_iter()
        .collect::<Result<Vec<_>, _>>();
    assert_eq!(
        read,
        Ok(vec![
            GeneralName::DnsName("a.example"),
            GeneralName::Other { tag: 0x87 },
            GeneralName::Other { tag: 0xa0 },
            GeneralName::DnsName("b.example"),
        ])
    );

    with_value(SUBJECT_ALT_NAME, &[0x30, 0x00]).refused(&[0x04, 0x02, 0x30, 0x00], 4, malformed);
    let text = tlv(0x30, &tlv(0x82, "é.example".as_bytes()));
    with_value(SUBJECT_ALT_NAME, &text).refused(&text, 4, |offset| {
        CertificateError::InvalidString { offset }
    });
    let universal = tlv(0x30, &tlv(0x16, b"a.example"));
    with_value(SUBJECT_ALT_NAME, &universal).refused(&universal, 2, malformed);
}

/// INVARIANT: a name takes the encoding that RFC 5280 defines for its tag. A constructed
/// dNSName, a primitive directoryName and a tag outside the list are refused at the name.
#[test]
fn a_name_in_the_wrong_form_or_of_an_undefined_tag_is_refused() {
    for name in [
        tlv(0xa2, &tlv(0x16, b"a.example")),
        tlv(0x84, b"cn"),
        tlv(0x89, b"x"),
    ] {
        with_value(SUBJECT_ALT_NAME, &tlv(0x30, &name)).refused(&name, 0, malformed);
    }
}

#[test]
fn statements_give_their_types_or_their_raw_information() {
    // `QcRetentionPeriod` with 10 years, then `QcType` with two types.
    let period = [0x02, 0x01, 0x0a];
    let kinds = tlv(
        0x30,
        &[tlv(0x06, QC_TYPE_WALLET), tlv(0x06, &[0x2a, 0x03])].concat(),
    );
    let value = tlv(
        0x30,
        &[statement(3, &period), statement(6, &kinds)].concat(),
    );
    let der = with_statements(&[], &value).build();
    let read = Certificate::parse(&der)
        .expect("qcStatements")
        .qc_statements()
        .expect("the extension is present")
        .into_iter()
        .collect::<Result<Vec<_>, _>>()
        .expect("checked statements");
    let [retention, types] = read.as_slice() else {
        panic!("two statements: {read:?}")
    };
    assert_eq!(retention.info(), Some(period.as_slice()));
    assert_eq!(retention.types(), None);
    assert_eq!(types.info(), Some(kinds.as_slice()));
    let types = types.types().expect("a QcType");
    assert_eq!(
        types.iter().collect::<Vec<_>>(),
        [Ok(QC_TYPE_WALLET), Ok(&[0x2a, 0x03][..])]
    );

    // RFC 3739 and EN 319 412-5 give neither list a least size.
    for value in [tlv(0x30, &[]), tlv(0x30, &statement(6, &[0x30, 0x00]))] {
        assert!(Certificate::parse(&with_statements(&[], &value).build()).is_ok());
    }
}

/// INVARIANT: a `qcStatements` value that is not DER refuses the certificate. It never
/// reads as a certificate without the extension.
#[test]
fn statements_that_are_not_der_are_refused() {
    let tag = |expected, found| {
        move |offset| CertificateError::UnexpectedTag {
            offset,
            expected,
            found,
        }
    };
    let trailing = |offset| CertificateError::Trailing { offset };
    let truncated = |offset| CertificateError::Truncated { offset };
    let list = |content: &[u8]| tlv(0x30, content);

    // The value, a statement, its identifier, the list of types and one type.
    with_statements(&[], &[0x05, 0x00]).refused(&[0x04, 0x02, 0x05, 0x00], 2, tag(0x30, 0x05));
    let value = list(&[0x05, 0x00]);
    with_statements(&[], &value).refused(&value, 2, tag(0x30, 0x05));
    let value = list(&list(&[0x05, 0x00]));
    with_statements(&[], &value).refused(&value, 4, tag(0x06, 0x05));
    let value = statement(6, &[0x05, 0x00]);
    with_statements(&[], &list(&value)).refused(&value, 10, tag(0x30, 0x05));
    let value = statement(6, &list(&[0x05, 0x00]));
    with_statements(&[], &list(&value)).refused(&value, 12, tag(0x06, 0x05));
    let value = statement(6, &list(&tlv(0x06, &[0x80, 0x01])));
    with_statements(&[], &list(&value)).refused(&value, 14, malformed);

    // A QcType without its list, and bytes after each part.
    let value = statement(6, &[]);
    with_statements(&[], &list(&value)).refused(&value, 10, truncated);
    for number in [1, 6] {
        let value = statement(number, &[0x30, 0x00, 0x05, 0x00]);
        with_statements(&[], &list(&value)).refused(&value, 12, trailing);
    }
    let value = [0x30, 0x00, 0x05, 0x00];
    with_statements(&[], &value).refused(&value, 2, trailing);

    // Information that runs past its statement.
    let value = statement(1, &[0x02, 0x05, 0x01]);
    with_statements(&[], &list(&value)).refused(&value, 10, truncated);
}

/// INVARIANT: the information of a statement that the reader does not decode is DER at
/// every level.
#[test]
fn nested_statement_information_is_checked() {
    let boolean = |offset| CertificateError::InvalidBoolean { offset };
    let truncated = |offset| CertificateError::Truncated { offset };
    let nested = |levels: usize| (0..levels).fold(vec![0x05, 0x00], |inner, _| tlv(0x30, &inner));
    let read = |info: &[u8]| {
        let value = tlv(0x30, &statement(1, info));
        Certificate::parse(&with_statements(&[], &value).build()).map(drop)
    };
    // The information starts 10 bytes into its statement.
    let refused = |info: &[u8], at: usize, expected: &dyn Fn(usize) -> CertificateError| {
        let value = statement(1, info);
        with_statements(&[], &tlv(0x30, &value)).refused(&value, 10 + at, expected);
    };

    // An indefinite length, a length past its container and a boolean that is not DER.
    refused(&[0x30, 0x04, 0x30, 0x80, 0x00, 0x00], 3, &malformed);
    refused(&[0x30, 0x03, 0x30, 0x7f, 0x00], 2, &truncated);
    refused(&[0x30, 0x03, 0x01, 0x01, 0x05], 4, &boolean);
    // Tag 0, a primitive SEQUENCE and a constructed OCTET STRING.
    for info in [[0x00, 0x00], [0x10, 0x00], [0x24, 0x00]] {
        refused(&info, 0, &malformed);
    }
    // An integer, a null, a bit string and an identifier that are not DER.
    for info in [
        &[0x02, 0x02, 0x00, 0x01][..],
        &[0x05, 0x01, 0x00],
        &[0x03, 0x02, 0x01, 0x01],
        &[0x06, 0x02, 0x80, 0x01],
    ] {
        refused(info, 2, &malformed);
    }
    // The ninth SEQUENCE, after eight headers of two bytes.
    refused(&nested(9), 16, &malformed);

    // Each element is checked, not only the first, and a string is left to the caller.
    refused(&[0x30, 0x05, 0x05, 0x00, 0x01, 0x01, 0x05], 6, &boolean);
    let valid = [
        nested(8),
        vec![
            0x30, 0x0b, 0x02, 0x02, 0x00, 0x80, 0x03, 0x02, 0x07, 0x80, 0x81, 0x01, 0xff,
        ],
    ];
    for info in valid {
        assert_eq!(read(&info), Ok(()), "{info:02x?}");
    }

    // A fault after a valid statement and after a valid type.
    let second = statement(2, &[0x01, 0x01, 0x05]);
    let value = tlv(0x30, &[statement(1, &[]), second.clone()].concat());
    with_statements(&[], &value).refused(&second, 12, boolean);
    let value = statement(6, &tlv(0x30, &[0x06, 0x01, 0x2a, 0x05, 0x00]));
    with_statements(&[], &tlv(0x30, &value)).refused(&value, 15, |offset| {
        CertificateError::UnexpectedTag {
            offset,
            expected: 0x06,
            found: 0x05,
        }
    });
}

/// INVARIANT: each statement of a critical extension is critical, and the reader does not
/// know them all.
#[test]
fn critical_statements_are_refused() {
    let value = tlv(0x30, &statement(6, &[0x30, 0x00]));
    with_statements(&[0x01, 0x01, 0xff], &value).refused(&[0x06, 0x08, 0x2b], 0, |offset| {
        CertificateError::UnknownCriticalExtension { offset }
    });
}

/// INVARIANT: the `[3]` element holds exactly one SEQUENCE, so bytes after the list
/// are refused at their first byte, as an accepted certificate has no trailing data.
#[test]
fn bytes_after_the_extension_list_are_refused() {
    // keyUsage, critical: the BOOLEAN TRUE is the bytes 01 01 ff before the value.
    let list = extension(KEY_USAGE, &[0x01, 0x01, 0xff], &[0x03, 0x02, 0x07, 0x80]);
    let trailing = tlv(0x04, &[0x7e, 0x11, 0x22]);
    let parts = Parts {
        extensions: tlv(0xa3, &[tlv(0x30, &list), trailing.clone()].concat()),
        ..parts()
    };
    parts.refused(&trailing, 0, |offset| CertificateError::Trailing { offset });
}

#[test]
fn the_extension_list_has_from_1_to_the_limit() {
    let list = |count: u8| {
        (0..count)
            .map(|index| extension(0x40 + index, &[], &[0x05, 0x00]))
            .collect::<Vec<_>>()
    };
    let limit = u8::try_from(MAX_EXTENSIONS).expect("a small limit");
    assert!(Certificate::parse(&with_extensions(&list(limit)).build()).is_ok());
    let over = list(limit + 1);
    with_extensions(&over).refused(&over[MAX_EXTENSIONS], 0, |offset| {
        CertificateError::TooManyExtensions { offset }
    });
    with_extensions(&[]).refused(&[0xa3, 0x02, 0x30, 0x00], 4, malformed);

    let mut none = parts();
    none.extensions.clear();
    let der = none.build();
    let certificate = Certificate::parse(&der).expect("no extensions");
    assert_eq!(certificate.basic_constraints(), None);
    assert_eq!(certificate.key_usage(), None);
    assert_eq!(certificate.subject_alt_names(), None);
}
