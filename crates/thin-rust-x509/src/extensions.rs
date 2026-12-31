// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The extensions of a certificate.
//!
//! Four extensions have their values decoded: `basicConstraints`, `keyUsage`,
//! `subjectAltName` and `qcStatements`. Other extensions are checked for their structure
//! and for duplicates, and a critical one of them is refused. So is a critical
//! `qcStatements`, because each of its statements is then critical and the reader does not
//! know them all.

use crate::der::{
    BIT_STRING, BOOLEAN, Cursor, DNS_NAME, Element, INTEGER, OBJECT_IDENTIFIER, OCTET_STRING,
    SEQUENCE,
};
use crate::error::CertificateError;
use crate::statements::QcStatements;

/// The most extensions that one certificate may have. Each extension is compared with
/// the earlier ones, so this bounds the work of the comparison.
pub const MAX_EXTENSIONS: usize = 32;

/// `basicConstraints`, 2.5.29.19.
const BASIC_CONSTRAINTS: &[u8] = &[0x55, 0x1d, 0x13];
/// `keyUsage`, 2.5.29.15.
const KEY_USAGE: &[u8] = &[0x55, 0x1d, 0x0f];
/// `subjectAltName`, 2.5.29.17.
const SUBJECT_ALT_NAME: &[u8] = &[0x55, 0x1d, 0x11];
/// `qcStatements`, 1.3.6.1.5.5.7.1.3.
const QC_STATEMENTS: &[u8] = &[0x2b, 0x06, 0x01, 0x05, 0x05, 0x07, 0x01, 0x03];

/// The `basicConstraints` extension: whether the subject is a CA, and how many CAs may
/// follow it in a path.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BasicConstraints {
    ca: bool,
    path_length: Option<u32>,
}

impl BasicConstraints {
    /// Whether the subject is a certificate authority.
    #[must_use]
    pub const fn is_ca(&self) -> bool {
        self.ca
    }

    /// The most intermediate certificates that may follow this one. It is present only
    /// for a CA.
    #[must_use]
    pub const fn path_length(&self) -> Option<u32> {
        self.path_length
    }
}

/// The `keyUsage` extension: the bits that name what the key may do.
///
/// The bit names are those of RFC 5280 in order: `digitalSignature` is bit 0, and
/// `decipherOnly` is bit 8. Each accessor tests one of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct KeyUsage(u16);

impl KeyUsage {
    /// The bits as an integer, with the bit of RFC 5280 number `n` as `1 << n`.
    #[must_use]
    pub const fn bits(&self) -> u16 {
        self.0
    }

    /// `digitalSignature`, bit 0.
    #[must_use]
    pub const fn digital_signature(&self) -> bool {
        self.0 & (1 << 0) != 0
    }

    /// `nonRepudiation`, bit 1.
    #[must_use]
    pub const fn non_repudiation(&self) -> bool {
        self.0 & (1 << 1) != 0
    }

    /// `keyEncipherment`, bit 2.
    #[must_use]
    pub const fn key_encipherment(&self) -> bool {
        self.0 & (1 << 2) != 0
    }

    /// `dataEncipherment`, bit 3.
    #[must_use]
    pub const fn data_encipherment(&self) -> bool {
        self.0 & (1 << 3) != 0
    }

    /// `keyAgreement`, bit 4.
    #[must_use]
    pub const fn key_agreement(&self) -> bool {
        self.0 & (1 << 4) != 0
    }

    /// `keyCertSign`, bit 5.
    #[must_use]
    pub const fn key_cert_sign(&self) -> bool {
        self.0 & (1 << 5) != 0
    }

    /// `cRLSign`, bit 6.
    #[must_use]
    pub const fn crl_sign(&self) -> bool {
        self.0 & (1 << 6) != 0
    }

    /// `encipherOnly`, bit 7.
    #[must_use]
    pub const fn encipher_only(&self) -> bool {
        self.0 & (1 << 7) != 0
    }

    /// `decipherOnly`, bit 8.
    #[must_use]
    pub const fn decipher_only(&self) -> bool {
        self.0 & (1 << 8) != 0
    }
}

/// One name of the `subjectAltName` extension.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GeneralName<'a> {
    /// A `dNSName`, as the text of its `IA5String`.
    DnsName(&'a str),
    /// Any other form, which this reader checks as a context tag and does not decode.
    /// The tag is the byte that starts its encoding.
    Other {
        /// The tag of the name.
        tag: u8,
    },
}

/// The names of the `subjectAltName` extension, in order. See [`GeneralName`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SubjectAltNames<'a> {
    content: &'a [u8],
    content_offset: usize,
}

impl<'a> SubjectAltNames<'a> {
    /// The names, in order. The iterator yields an error only for a value that was not
    /// checked, which a certificate from [`Certificate::parse`](crate::Certificate::parse)
    /// never has.
    #[must_use]
    pub const fn iter(&self) -> AltNames<'a> {
        AltNames {
            names: Cursor::new(self.content, self.content_offset),
        }
    }
}

impl<'a> IntoIterator for &SubjectAltNames<'a> {
    type Item = Result<GeneralName<'a>, CertificateError>;
    type IntoIter = AltNames<'a>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

/// The names of a `subjectAltName`, in order. See [`SubjectAltNames::iter`].
#[derive(Clone, Debug)]
pub struct AltNames<'a> {
    names: Cursor<'a>,
}

impl<'a> Iterator for AltNames<'a> {
    type Item = Result<GeneralName<'a>, CertificateError>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.names.is_empty() {
            return None;
        }
        let element = match self.names.next() {
            Ok(element) => element,
            Err(error) => {
                self.names = Cursor::new(&[], 0);
                return Some(Err(error));
            }
        };
        Some(general_name(element))
    }
}

/// The extensions that the reader decodes, each at most once.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct Extensions<'a> {
    pub(crate) basic_constraints: Option<BasicConstraints>,
    pub(crate) key_usage: Option<KeyUsage>,
    pub(crate) subject_alt_names: Option<SubjectAltNames<'a>>,
    pub(crate) qc_statements: Option<QcStatements<'a>>,
}

/// Reads the `[3]` element of a certificate: a SEQUENCE of extensions.
pub(crate) fn read(element: Element<'_>) -> Result<Extensions<'_>, CertificateError> {
    // The `[3]` element holds exactly one SEQUENCE; bytes after it are refused.
    let mut outer = element.children();
    let sequence = outer.expect(SEQUENCE)?;
    outer.finish()?;
    let first = sequence.children();
    let mut list = first;
    if list.is_empty() {
        return Err(CertificateError::Malformed {
            offset: list.offset(),
        });
    }
    let mut count = 0;
    let mut found = Extensions::default();
    while !list.is_empty() {
        let offset = list.offset();
        count += 1;
        if count > MAX_EXTENSIONS {
            return Err(CertificateError::TooManyExtensions { offset });
        }
        let mut fields = list.expect(SEQUENCE)?.children();
        let identifier = fields.identifier()?;
        let mut critical = false;
        if fields.peek_tag() == Some(BOOLEAN) {
            let flag = fields.expect(BOOLEAN)?;
            match flag.content {
                [0xff] => critical = true,
                _ => {
                    return Err(CertificateError::InvalidBoolean {
                        offset: flag.content_offset,
                    });
                }
            }
        }
        let value = fields.expect(OCTET_STRING)?;
        fields.finish()?;

        if repeats_earlier(first, offset, identifier.content)? {
            return Err(CertificateError::DuplicateExtension { offset });
        }
        match identifier.content {
            BASIC_CONSTRAINTS => found.basic_constraints = Some(basic_constraints(value)?),
            KEY_USAGE => found.key_usage = Some(key_usage(value)?),
            SUBJECT_ALT_NAME => found.subject_alt_names = Some(subject_alt_names(value)?),
            QC_STATEMENTS if !critical => found.qc_statements = Some(QcStatements::read(value)?),
            _ if critical => {
                return Err(CertificateError::UnknownCriticalExtension {
                    offset: identifier.offset,
                });
            }
            _ => {}
        }
    }
    Ok(found)
}

/// Whether an extension that starts before `end` has the object identifier
/// `identifier`. The extensions before `end` were read when the reader reached them,
/// so reading them again cannot fail.
fn repeats_earlier(
    first: Cursor<'_>,
    end: usize,
    identifier: &[u8],
) -> Result<bool, CertificateError> {
    let mut earlier = first;
    while earlier.offset() < end {
        let other = earlier
            .expect(SEQUENCE)?
            .children()
            .expect(OBJECT_IDENTIFIER)?;
        if other.content == identifier {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The value of basicConstraints: `SEQUENCE { cA BOOLEAN DEFAULT FALSE, pathLen INTEGER
/// OPTIONAL }`. DER omits a FALSE `cA`, and a path length is present only for a CA.
fn basic_constraints(value: Element<'_>) -> Result<BasicConstraints, CertificateError> {
    let mut outer = value.children();
    let sequence_element = outer.expect(SEQUENCE)?;
    outer.finish()?;
    let mut sequence = sequence_element.children();
    let mut ca = false;
    if sequence.peek_tag() == Some(BOOLEAN) {
        let flag = sequence.expect(BOOLEAN)?;
        match flag.content {
            [0xff] => ca = true,
            _ => {
                return Err(CertificateError::InvalidBoolean {
                    offset: flag.content_offset,
                });
            }
        }
    }
    let mut path_length = None;
    if sequence.peek_tag() == Some(INTEGER) {
        let number = sequence.expect(INTEGER)?;
        if !ca {
            return Err(CertificateError::Malformed {
                offset: number.offset,
            });
        }
        path_length = Some(non_negative(number)?);
    }
    sequence.finish()?;
    Ok(BasicConstraints { ca, path_length })
}

/// The value of a non-negative INTEGER that fits 32 bits.
fn non_negative(number: Element<'_>) -> Result<u32, CertificateError> {
    let malformed = CertificateError::Malformed {
        offset: number.content_offset,
    };
    let content = number.content;
    let digits = match content {
        [] => return Err(malformed),
        [first, ..] if *first & 0x80 != 0 => return Err(malformed),
        // A zero that the next byte does not need is not minimal.
        [0, second, ..] if *second & 0x80 == 0 => return Err(malformed),
        [0, rest @ ..] if !rest.is_empty() => rest,
        digits => digits,
    };
    if digits.len() > 4 {
        return Err(malformed);
    }
    Ok(digits
        .iter()
        .fold(0_u32, |value, &byte| (value << 8) | u32::from(byte)))
}

/// The value of `keyUsage`: a named bit string of one or two bytes, whose unused bits
/// are the trailing zeros of its last byte, as DER gives it.
fn key_usage(value: Element<'_>) -> Result<KeyUsage, CertificateError> {
    let mut inner = value.children();
    let bits = inner.expect(BIT_STRING)?;
    inner.finish()?;
    let malformed = CertificateError::Malformed {
        offset: bits.content_offset,
    };
    let (&unused, bytes) = bits.content.split_first().ok_or(malformed)?;
    let (&last, _) = bytes.split_last().ok_or(malformed)?;
    if bytes.len() > 2 || last == 0 || unused > 7 || u32::from(unused) != last.trailing_zeros() {
        return Err(malformed);
    }
    let mut value = 0_u16;
    for (index, &byte) in bytes.iter().enumerate() {
        value |= u16::from(byte.reverse_bits()) << (8 * index);
    }
    Ok(KeyUsage(value))
}

/// The value of `subjectAltName`: a non-empty SEQUENCE of `GeneralName`.
fn subject_alt_names(value: Element<'_>) -> Result<SubjectAltNames<'_>, CertificateError> {
    let mut inner = value.children();
    let sequence = inner.expect(SEQUENCE)?;
    inner.finish()?;
    if sequence.content.is_empty() {
        return Err(CertificateError::Malformed {
            offset: sequence.content_offset,
        });
    }
    let names = SubjectAltNames {
        content: sequence.content,
        content_offset: sequence.content_offset,
    };
    for name in &names {
        name?;
    }
    Ok(names)
}

/// One `GeneralName` of RFC 5280 section 4.2.1.6, in its defined encoding. A `dNSName`
/// is checked as an `IA5String`. The other names are returned by their tag and their
/// content is not read. A tag outside the list, or the wrong form of a listed tag, is
/// refused.
fn general_name(element: Element<'_>) -> Result<GeneralName<'_>, CertificateError> {
    match element.tag {
        DNS_NAME => match core::str::from_utf8(element.content) {
            Ok(text) if text.is_ascii() => Ok(GeneralName::DnsName(text)),
            _ => Err(CertificateError::InvalidString {
                offset: element.content_offset,
            }),
        },
        // Primitive: rfc822Name, uniformResourceIdentifier, iPAddress, registeredID.
        // Constructed: otherName, x400Address, directoryName, ediPartyName.
        tag @ (0x81 | 0x86 | 0x87 | 0x88 | 0xa0 | 0xa3 | 0xa4 | 0xa5) => {
            Ok(GeneralName::Other { tag })
        }
        _ => Err(CertificateError::Malformed {
            offset: element.offset,
        }),
    }
}
