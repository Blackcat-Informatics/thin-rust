// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The `qcStatements` extension of RFC 3739 section 3.2.6: `SEQUENCE OF SEQUENCE {
//! statementId OBJECT IDENTIFIER, statementInfo ANY OPTIONAL }`.
//!
//! One statement has its information decoded: `QcType` of ETSI EN 319 412-5, a
//! `SEQUENCE OF OBJECT IDENTIFIER`.

use crate::der::{Cursor, Element, SEQUENCE};
use crate::error::CertificateError;

/// The type `id-etsi-qct-pid` of ETSI TS 119 412-6, 0.4.0.194126.1.1: the certificate of
/// a provider of person identification data. These are the content bytes of the object
/// identifier, as [`QcTypes::iter`] gives them.
pub const QC_TYPE_PID: &[u8] = &[0x04, 0x00, 0x8b, 0xec, 0x4e, 0x01, 0x01];
/// The type `id-etsi-qct-wal` of ETSI TS 119 412-6, 0.4.0.194126.1.2: the certificate of
/// a wallet provider. The form is that of [`QC_TYPE_PID`].
pub const QC_TYPE_WALLET: &[u8] = &[0x04, 0x00, 0x8b, 0xec, 0x4e, 0x01, 0x02];

/// `id-etsi-qcs-QcType`, 0.4.0.1862.1.6.
const QC_TYPE: &[u8] = &[0x04, 0x00, 0x8e, 0x46, 0x01, 0x06];

/// The statements of the `qcStatements` extension, in order. See [`QcStatement`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct QcStatements<'a> {
    content: &'a [u8],
    content_offset: usize,
}

impl<'a> QcStatements<'a> {
    /// Reads the value of the extension and checks every statement of it.
    pub(crate) fn read(value: Element<'a>) -> Result<Self, CertificateError> {
        let mut outer = value.children();
        let sequence = outer.expect(SEQUENCE)?;
        outer.finish()?;
        let statements = Self {
            content: sequence.content,
            content_offset: sequence.content_offset,
        };
        for statement in &statements {
            statement?;
        }
        Ok(statements)
    }

    /// The statements, in order. The iterator yields an error only for a value that was
    /// not checked, which a certificate from
    /// [`Certificate::parse`](crate::Certificate::parse) never has.
    #[must_use]
    pub const fn iter(&self) -> QcStatementIter<'a> {
        QcStatementIter {
            statements: Cursor::new(self.content, self.content_offset),
        }
    }
}

impl<'a> IntoIterator for &QcStatements<'a> {
    type Item = Result<QcStatement<'a>, CertificateError>;
    type IntoIter = QcStatementIter<'a>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

/// The statements of a `qcStatements`, in order. See [`QcStatements::iter`].
#[derive(Clone, Debug)]
pub struct QcStatementIter<'a> {
    statements: Cursor<'a>,
}

impl<'a> Iterator for QcStatementIter<'a> {
    type Item = Result<QcStatement<'a>, CertificateError>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.statements.is_empty() {
            return None;
        }
        let statement = self.statements.expect(SEQUENCE).and_then(QcStatement::read);
        if statement.is_err() {
            self.statements = Cursor::new(&[], 0);
        }
        Some(statement)
    }
}

/// One statement: its identifier, and the information that the identifier defines.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct QcStatement<'a> {
    identifier: &'a [u8],
    info: Option<&'a [u8]>,
    types: Option<QcTypes<'a>>,
}

impl<'a> QcStatement<'a> {
    fn read(statement: Element<'a>) -> Result<Self, CertificateError> {
        let mut fields = statement.children();
        let identifier = fields.identifier()?.content;
        if identifier == QC_TYPE {
            let list = fields.expect(SEQUENCE)?;
            fields.finish()?;
            let types = QcTypes {
                content: list.content,
                content_offset: list.content_offset,
            };
            for kind in &types {
                kind?;
            }
            return Ok(Self {
                identifier,
                info: Some(list.whole),
                types: Some(types),
            });
        }
        let info = if fields.is_empty() {
            None
        } else {
            let element = fields.next()?;
            element.check()?;
            Some(element.whole)
        };
        fields.finish()?;
        Ok(Self {
            identifier,
            info,
            types: None,
        })
    }

    /// The content bytes of the object identifier of the statement, which are its DER
    /// encoding without the tag and the length.
    #[must_use]
    pub const fn identifier(&self) -> &'a [u8] {
        self.identifier
    }

    /// The information of the statement as one DER element with its tag and length, when
    /// the statement has any.
    ///
    /// The reader decodes a `QcType` and no other. In the information of another
    /// statement it checks the tags and lengths at every level, the form of each
    /// universal type and the value of each boolean, integer, enumeration, null, bit
    /// string and object identifier. It does not check the characters of a string, a
    /// time, the order of a set or the content of an element of another class, which
    /// depend on the syntax of the statement. A certificate is refused when this
    /// information nests more than 8 constructed elements or has a tag number of 31 or
    /// more.
    #[must_use]
    pub const fn info(&self) -> Option<&'a [u8]> {
        self.info
    }

    /// The types that the statement declares, when it is the `QcType` of ETSI EN 319
    /// 412-5, 0.4.0.1862.1.6.
    #[must_use]
    pub const fn types(&self) -> Option<QcTypes<'a>> {
        self.types
    }
}

/// The types of a `QcType` statement, in order. The list can be empty.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct QcTypes<'a> {
    content: &'a [u8],
    content_offset: usize,
}

impl<'a> QcTypes<'a> {
    /// The content bytes of the object identifier of each type, in order. Compare them
    /// with [`QC_TYPE_PID`] or [`QC_TYPE_WALLET`]. The iterator yields an error only for
    /// a value that was not checked, which a certificate from
    /// [`Certificate::parse`](crate::Certificate::parse) never has.
    #[must_use]
    pub const fn iter(&self) -> QcTypeIter<'a> {
        QcTypeIter {
            types: Cursor::new(self.content, self.content_offset),
        }
    }
}

impl<'a> IntoIterator for &QcTypes<'a> {
    type Item = Result<&'a [u8], CertificateError>;
    type IntoIter = QcTypeIter<'a>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

/// The types of a `QcType` statement, in order. See [`QcTypes::iter`].
#[derive(Clone, Debug)]
pub struct QcTypeIter<'a> {
    types: Cursor<'a>,
}

impl<'a> Iterator for QcTypeIter<'a> {
    type Item = Result<&'a [u8], CertificateError>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.types.is_empty() {
            return None;
        }
        let kind = self.types.identifier().map(|element| element.content);
        if kind.is_err() {
            self.types = Cursor::new(&[], 0);
        }
        Some(kind)
    }
}
