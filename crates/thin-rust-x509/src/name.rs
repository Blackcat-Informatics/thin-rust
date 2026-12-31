// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The names of the subject and the issuer.
//!
//! A name is a sequence of relative distinguished names, and each holds a set of
//! attributes. The reader checks the whole structure when it reads a certificate, so
//! iterating the attributes later yields only what was checked.

use crate::der::{Cursor, Element, IA5_STRING, PRINTABLE_STRING, SEQUENCE, SET, UTF8_STRING};
use crate::error::CertificateError;

/// The attribute types that [`Name::attributes`] returns, by their object identifiers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AttributeKind {
    /// `countryName`, 2.5.4.6.
    CountryName,
    /// `organizationName`, 2.5.4.10.
    OrganizationName,
    /// `organizationIdentifier`, 2.5.4.97.
    OrganizationIdentifier,
    /// `commonName`, 2.5.4.3.
    CommonName,
}

/// One attribute of a name, with the text of its value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Attribute<'a> {
    /// The type of the attribute.
    pub kind: AttributeKind,
    /// The value, as the text of its string.
    pub text: &'a str,
}

/// A name, as the bytes of its content.
///
/// The name is checked when the certificate is read. Each attribute of one of the four
/// kinds has a value that is a `UTF8String`, a `PrintableString` or an `IA5String`, and its
/// text is valid for that type. Attributes of other types are read as DER and are not
/// returned.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Name<'a> {
    content: &'a [u8],
    content_offset: usize,
}

impl<'a> Name<'a> {
    /// The name in `element`, a SEQUENCE, after a check of every attribute.
    pub(crate) fn read(element: Element<'a>) -> Result<Self, CertificateError> {
        let name = Self {
            content: element.content,
            content_offset: element.content_offset,
        };
        for attribute in name.attributes() {
            attribute?;
        }
        Ok(name)
    }

    /// The attributes of the name that this reader returns, in the order of the name.
    ///
    /// The iterator yields an error only when the name was not checked by
    /// [`Certificate::parse`](crate::Certificate::parse), which never returns one.
    #[must_use]
    pub const fn attributes(&self) -> Attributes<'a> {
        Attributes {
            relative_names: Cursor::new(self.content, self.content_offset),
            set: None,
            previous: &[],
        }
    }
}

/// The attributes of a name, in order. See [`Name::attributes`].
#[derive(Clone, Debug)]
pub struct Attributes<'a> {
    relative_names: Cursor<'a>,
    set: Option<Cursor<'a>>,
    /// The encoding of the attribute before the next one in the same set.
    previous: &'a [u8],
}

impl<'a> Iterator for Attributes<'a> {
    type Item = Result<Attribute<'a>, CertificateError>;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if let Some(mut attributes) = self.set {
                if !attributes.is_empty() {
                    let entry = match attributes.expect(SEQUENCE) {
                        Ok(entry) => entry,
                        Err(error) => return Some(Err(self.stop(error))),
                    };
                    // DER sorts the members of a set by their encodings.
                    if entry.whole < self.previous {
                        let error = CertificateError::Malformed {
                            offset: entry.offset,
                        };
                        return Some(Err(self.stop(error)));
                    }
                    self.previous = entry.whole;
                    self.set = Some(attributes);
                    match attribute(entry) {
                        Ok(Some(found)) => return Some(Ok(found)),
                        Ok(None) => continue,
                        Err(error) => return Some(Err(self.stop(error))),
                    }
                }
                self.set = None;
            }
            if self.relative_names.is_empty() {
                return None;
            }
            let members = match self.relative_names.expect(SET) {
                Ok(members) => members,
                Err(error) => return Some(Err(self.stop(error))),
            };
            // A relative distinguished name holds at least one attribute.
            if members.content.is_empty() {
                let error = CertificateError::Malformed {
                    offset: members.content_offset,
                };
                return Some(Err(self.stop(error)));
            }
            self.set = Some(members.children());
            self.previous = &[];
        }
    }
}

impl Attributes<'_> {
    /// Ends the iteration after an error, so that no later item is returned.
    fn stop(&mut self, error: CertificateError) -> CertificateError {
        self.relative_names = Cursor::new(&[], 0);
        self.set = None;
        error
    }
}

/// The attribute in `entry`, when its type is one of the four kinds.
fn attribute(entry: Element<'_>) -> Result<Option<Attribute<'_>>, CertificateError> {
    let mut children = entry.children();
    let identifier = children.identifier()?;
    let value = children.next()?;
    children.finish()?;
    let kind = match identifier.content {
        [0x55, 0x04, 0x06] => AttributeKind::CountryName,
        [0x55, 0x04, 0x0a] => AttributeKind::OrganizationName,
        [0x55, 0x04, 0x61] => AttributeKind::OrganizationIdentifier,
        [0x55, 0x04, 0x03] => AttributeKind::CommonName,
        _ => return Ok(None),
    };
    Ok(Some(Attribute {
        kind,
        text: string(value)?,
    }))
}

/// The text of a string of one of the three types that names take.
fn string(element: Element<'_>) -> Result<&str, CertificateError> {
    let allowed: fn(&str) -> bool = match element.tag {
        UTF8_STRING => |_| true,
        IA5_STRING => str::is_ascii,
        PRINTABLE_STRING => |text| text.bytes().all(is_printable),
        _ => {
            return Err(CertificateError::UnsupportedString {
                offset: element.offset,
            });
        }
    };
    match core::str::from_utf8(element.content) {
        Ok(text) if allowed(text) => Ok(text),
        _ => Err(CertificateError::InvalidString {
            offset: element.content_offset,
        }),
    }
}

/// The printable characters of ASN.1: letters, digits, space and `'()+,-./:=?`.
const fn is_printable(byte: u8) -> bool {
    matches!(
        byte,
        b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b' '
            | b'\''
            | b'('
            | b')'
            | b'+'
            | b','
            | b'-'
            | b'.'
            | b'/'
            | b':'
            | b'='
            | b'?'
    )
}
