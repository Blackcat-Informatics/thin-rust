// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Reading the DER encoding one element at a time.
//!
//! A cursor walks the content of one container. Each element it returns has the
//! bytes of its whole encoding and of its content, with the offset of each in the
//! certificate. Work grows with the bytes that a cursor passes: a length is read
//! once and a container is walked once by each of its readers.

use crate::error::CertificateError;

pub(crate) const BOOLEAN: u8 = 0x01;
pub(crate) const INTEGER: u8 = 0x02;
pub(crate) const BIT_STRING: u8 = 0x03;
pub(crate) const OCTET_STRING: u8 = 0x04;
pub(crate) const NULL: u8 = 0x05;
pub(crate) const OBJECT_IDENTIFIER: u8 = 0x06;
pub(crate) const ENUMERATED: u8 = 0x0a;
pub(crate) const UTF8_STRING: u8 = 0x0c;
pub(crate) const PRINTABLE_STRING: u8 = 0x13;
pub(crate) const IA5_STRING: u8 = 0x16;
pub(crate) const UTC_TIME: u8 = 0x17;
pub(crate) const GENERALIZED_TIME: u8 = 0x18;
pub(crate) const SEQUENCE: u8 = 0x30;
pub(crate) const SET: u8 = 0x31;
/// The implicit tag `[2]` of a `dNSName` in a `GeneralName`.
pub(crate) const DNS_NAME: u8 = 0x82;
/// The explicit tag `[0]` of the version.
pub(crate) const VERSION: u8 = 0xa0;
/// The implicit tag `[1]` of the issuer unique identifier, refused in this version.
pub(crate) const ISSUER_UNIQUE_ID: u8 = 0x81;
/// The implicit tag `[2]` of the subject unique identifier, refused in this version.
pub(crate) const SUBJECT_UNIQUE_ID: u8 = 0x82;
/// The explicit tag `[3]` of the extensions.
pub(crate) const EXTENSIONS: u8 = 0xa3;

/// The most constructed elements, one inside another, that [`Element::check`] follows.
const MAX_DEPTH: usize = 8;

/// The bits of a tag that give its class, which are zero for a universal type.
const CLASS: u8 = 0xc0;
/// The bit of a tag that marks a constructed element.
const CONSTRUCTED: u8 = 0x20;

/// One element: the tag, the whole encoding and the content.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Element<'a> {
    pub(crate) tag: u8,
    /// The offset of the tag in the certificate.
    pub(crate) offset: usize,
    /// The offset of the first content byte in the certificate.
    pub(crate) content_offset: usize,
    /// The tag, the length and the content.
    pub(crate) whole: &'a [u8],
    pub(crate) content: &'a [u8],
}

impl<'a> Element<'a> {
    /// A cursor over the elements that this element contains.
    pub(crate) const fn children(&self) -> Cursor<'a> {
        Cursor::new(self.content, self.content_offset)
    }

    /// Checks this element and each element inside it, for a syntax that the reader
    /// does not know.
    ///
    /// The tags and lengths at every level are checked, with the form of each universal
    /// type and the value of a boolean, integer, enumeration, null, bit string and
    /// object identifier. The elements that are open are kept in a fixed array, so the
    /// check does not recurse, and each byte of a header is read once.
    pub(crate) fn check(self) -> Result<(), CertificateError> {
        let mut open = [Cursor::new(&[], 0); MAX_DEPTH];
        let mut depth = 0;
        let mut element = self;
        loop {
            element.check_value()?;
            if element.tag & CONSTRUCTED != 0 {
                let level = open.get_mut(depth).ok_or(CertificateError::Malformed {
                    offset: element.offset,
                })?;
                *level = element.children();
                depth += 1;
            }
            element = loop {
                let Some(top) = depth.checked_sub(1) else {
                    return Ok(());
                };
                match open.get_mut(top) {
                    Some(cursor) if !cursor.is_empty() => break cursor.next()?,
                    _ => depth = top,
                }
            };
        }
    }

    /// Checks the form and the value of a universal type. The meaning of another
    /// class is not known here.
    fn check_value(&self) -> Result<(), CertificateError> {
        if self.tag & CLASS != 0 {
            return Ok(());
        }
        let number = self.tag & 0x1f;
        // EXTERNAL, EMBEDDED PDV, SEQUENCE, SET and CHARACTER STRING are constructed.
        // DER gives each other type the primitive form.
        let constructed = matches!(number, 8 | 11 | 16 | 17 | 29);
        if number == 0 || constructed != (self.tag & CONSTRUCTED != 0) {
            return Err(CertificateError::Malformed {
                offset: self.offset,
            });
        }
        let valid = match self.tag {
            BOOLEAN => {
                return match self.content {
                    [0x00 | 0xff] => Ok(()),
                    _ => Err(CertificateError::InvalidBoolean {
                        offset: self.content_offset,
                    }),
                };
            }
            INTEGER | ENUMERATED => !matches!(
                self.content,
                [] | [0x00, 0x00..=0x7f, ..] | [0xff, 0x80..=0xff, ..]
            ),
            NULL => self.content.is_empty(),
            BIT_STRING => match self.content {
                [0] => true,
                [unused @ 0..=7, .., last] => u32::from(*unused) <= last.trailing_zeros(),
                _ => false,
            },
            OBJECT_IDENTIFIER => return self.check_arcs(),
            _ => true,
        };
        if valid {
            Ok(())
        } else {
            Err(CertificateError::Malformed {
                offset: self.content_offset,
            })
        }
    }

    /// Checks the content of an object identifier.
    ///
    /// Each arc is a run of bytes whose last one is below 128. An arc with a first byte
    /// of 128 has a superfluous leading zero, which DER does not allow.
    fn check_arcs(&self) -> Result<(), CertificateError> {
        let mut starts_arc = true;
        for (index, &byte) in self.content.iter().enumerate() {
            if starts_arc && byte == 0x80 {
                return Err(CertificateError::Malformed {
                    offset: self.content_offset + index,
                });
            }
            starts_arc = byte < 0x80;
        }
        if self.content.is_empty() || !starts_arc {
            return Err(CertificateError::Malformed {
                offset: self.content_offset,
            });
        }
        Ok(())
    }
}

/// A cursor over the elements of one container.
///
/// `base` is the offset of `input[0]` in the certificate, so every offset that the
/// cursor reports is an offset of the certificate.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Cursor<'a> {
    input: &'a [u8],
    base: usize,
    at: usize,
}

impl<'a> Cursor<'a> {
    pub(crate) const fn new(input: &'a [u8], base: usize) -> Self {
        Self { input, base, at: 0 }
    }

    pub(crate) const fn is_empty(&self) -> bool {
        self.at >= self.input.len()
    }

    /// The offset of the next element in the certificate.
    pub(crate) const fn offset(&self) -> usize {
        self.base + self.at
    }

    /// The tag of the next element, when there is one.
    pub(crate) fn peek_tag(&self) -> Option<u8> {
        self.input.get(self.at).copied()
    }

    /// Refuses any element that the container still holds.
    pub(crate) fn finish(&self) -> Result<(), CertificateError> {
        if self.is_empty() {
            Ok(())
        } else {
            Err(CertificateError::Trailing {
                offset: self.offset(),
            })
        }
    }

    /// The next element, whatever its tag.
    pub(crate) fn next(&mut self) -> Result<Element<'a>, CertificateError> {
        let start = self.at;
        let tag = *self.input.get(start).ok_or(CertificateError::Truncated {
            offset: self.offset(),
        })?;
        // A tag number of 31 or more is the high form, which this reader does not use.
        if tag & 0x1f == 0x1f {
            return Err(CertificateError::Malformed {
                offset: self.offset(),
            });
        }
        let (length, header) = self.length(start)?;
        let content_start = start
            .checked_add(header)
            .ok_or(CertificateError::Truncated {
                offset: self.base + start,
            })?;
        let end = content_start
            .checked_add(length)
            .ok_or(CertificateError::Truncated {
                offset: self.base + start,
            })?;
        let whole = self
            .input
            .get(start..end)
            .ok_or(CertificateError::Truncated {
                offset: self.base + start,
            })?;
        let content = self
            .input
            .get(content_start..end)
            .ok_or(CertificateError::Truncated {
                offset: self.base + start,
            })?;
        self.at = end;
        Ok(Element {
            tag,
            offset: self.base + start,
            content_offset: self.base + content_start,
            whole,
            content,
        })
    }

    /// The next element, which has the tag `tag`.
    pub(crate) fn expect(&mut self, tag: u8) -> Result<Element<'a>, CertificateError> {
        let offset = self.offset();
        let element = self.next()?;
        if element.tag == tag {
            Ok(element)
        } else {
            Err(CertificateError::UnexpectedTag {
                offset,
                expected: tag,
                found: element.tag,
            })
        }
    }

    /// The next element, which is an object identifier.
    pub(crate) fn identifier(&mut self) -> Result<Element<'a>, CertificateError> {
        let element = self.expect(OBJECT_IDENTIFIER)?;
        element.check_arcs()?;
        Ok(element)
    }

    /// The content length and the header length of the element at `start`.
    ///
    /// DER allows only the short form below 128 and the long form with the fewest
    /// bytes, so each other spelling is refused, and so is the indefinite form.
    fn length(&self, start: usize) -> Result<(usize, usize), CertificateError> {
        let first = *self
            .input
            .get(start + 1)
            .ok_or(CertificateError::Truncated {
                offset: self.base + start,
            })?;
        if first < 0x80 {
            return Ok((usize::from(first), 2));
        }
        if first == 0x80 {
            return Err(CertificateError::Malformed {
                offset: self.base + start + 1,
            });
        }
        let count = usize::from(first & 0x7f);
        // Four bytes give 4 GiB, far above the limit of a certificate.
        if count > 4 {
            return Err(CertificateError::Malformed {
                offset: self.base + start + 1,
            });
        }
        let bytes =
            self.input
                .get(start + 2..start + 2 + count)
                .ok_or(CertificateError::Truncated {
                    offset: self.base + start,
                })?;
        if bytes.first() == Some(&0) {
            return Err(CertificateError::Malformed {
                offset: self.base + start + 2,
            });
        }
        let length = bytes
            .iter()
            .fold(0_usize, |value, &byte| (value << 8) | usize::from(byte));
        if length < 0x80 {
            return Err(CertificateError::Malformed {
                offset: self.base + start + 2,
            });
        }
        Ok((length, 2 + count))
    }
}
