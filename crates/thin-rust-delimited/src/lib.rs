// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Read and write delimited UTF-8 text in caller buffers. Each field retains
//! its raw spelling. Plain lines use a separate grammar with no field rules.
//! The library neither allocates nor opens files.

#![forbid(unsafe_code)]
#![no_std]

mod fragment;
mod lines;
mod read;
mod write;

pub use fragment::{Fragment, FragmentReader, VisitError};
pub use lines::{Line, LineForm, Lines, leading_mark, line_form, lines};
pub use read::{Field, Reader, StreamReader, Summary};
pub use write::{Prepared, Quote, Writer};

/// Compile the record replay example in the crate guide.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeExamples;

use core::fmt;
use thin_rust_error::{ErrorValue, ErrorVisitor, StructuredError};

const MARK: &[u8] = b"\xef\xbb\xbf";

/// The byte sequence immediately after a field.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum End {
    /// Another field follows in the same record.
    Delimiter,
    /// Line feed.
    Lf,
    /// Carriage return and line feed.
    CrLf,
    /// Carriage return alone.
    Cr,
    /// End of input with no record terminator.
    Eof,
}

/// The record endings admitted outside quotes. All allow a final
/// record without a terminator. A CR followed by LF forms a single ending.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Endings {
    /// Only LF.
    Lf,
    /// Only CRLF.
    CrLf,
    /// Either LF or CRLF.
    Either,
    /// LF, CRLF or CR.
    Any,
}

impl Endings {
    const fn allows(self, end: End) -> bool {
        match end {
            End::Delimiter | End::Eof => true,
            End::Lf => !matches!(self, Self::CrLf),
            End::CrLf => !matches!(self, Self::Lf),
            End::Cr => matches!(self, Self::Any),
        }
    }
}

/// Meaning of a bare field. A quoted field always carries text.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Null {
    /// Every field carries text.
    Never,
    /// A bare empty field means null.
    Empty,
    /// A field consisting of this single ASCII byte means null.
    Marker(u8),
}

impl Null {
    #[inline]
    fn matches(self, text: &[u8]) -> bool {
        match self {
            Self::Never => false,
            Self::Empty => text.is_empty(),
            Self::Marker(marker) => text == [marker],
        }
    }

    fn spelling(&self) -> Option<&[u8]> {
        match self {
            Self::Never => None,
            Self::Empty => Some(&[]),
            Self::Marker(b) => Some(core::slice::from_ref(b)),
        }
    }
}

/// Treatment of the initial UTF-8 byte order mark.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Mark {
    /// Refuse the mark at byte zero.
    Reject,
    /// Consume one mark before reading the first field.
    Strip,
    /// Read the mark as part of the first value.
    Keep,
}

/// Controls for one stream of records. A delimiter, quote and null marker
/// must be distinct ASCII bytes other than CR or LF.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Dialect {
    /// Separates bare or quoted fields.
    pub delimiter: u8,
    /// Encloses a quoted field. A doubled quote represents one quote.
    pub quote: u8,
    /// Allowed endings outside quoted fields.
    pub endings: Endings,
    /// Treatment of an initial mark.
    pub mark: Mark,
    /// Which bare field, if any, denotes absence.
    pub null: Null,
}

impl Dialect {
    /// Comma, double quote, LF or CRLF, no leading mark, every field text.
    pub const CSV: Self = Self {
        delimiter: b',',
        quote: b'"',
        endings: Endings::Either,
        mark: Mark::Reject,
        null: Null::Never,
    };
    /// The same grammar as [CSV](Self::CSV) with a tab delimiter.
    pub const TSV: Self = Self {
        delimiter: b'\t',
        ..Self::CSV
    };
    /// CSV with CR also allowed and an optional initial mark consumed.
    pub const PERMISSIVE: Self = Self {
        endings: Endings::Any,
        mark: Mark::Strip,
        ..Self::CSV
    };

    fn check(self) -> Result<(), Error> {
        let valid = |b: u8| b.is_ascii() && !matches!(b, b'\r' | b'\n');
        if self.delimiter == self.quote
            || !valid(self.delimiter)
            || !valid(self.quote)
            || matches!(self.null, Null::Marker(b) if !valid(b) || b == self.delimiter || b == self.quote)
        {
            return Err(Error::at(Kind::Dialect, 0));
        }
        Ok(())
    }

    fn suffix(&self, end: End) -> &[u8] {
        match end {
            End::Delimiter => core::slice::from_ref(&self.delimiter),
            End::Lf => b"\n",
            End::CrLf => b"\r\n",
            End::Cr => b"\r",
            End::Eof => &[],
        }
    }
}

/// Required field count per record.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Width {
    /// Require the first record's field count on every later record.
    First,
    /// Permit records of unequal width.
    Any,
    /// Require this many fields, including empty ones.
    Fixed(usize),
}

/// Inclusive input ceilings. A zero ceiling admits zero of that quantity.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Limits {
    /// Total records.
    pub records: usize,
    /// Fields in each record.
    pub fields: usize,
    /// Bytes per record, including delimiters and quotes but excluding the ending.
    pub record_bytes: usize,
    /// Bytes per field as written, including its quotes.
    pub field_bytes: usize,
}

impl Limits {
    /// Allow any quantity that fits in the input slice.
    pub const UNBOUNDED: Self = Self {
        records: usize::MAX,
        fields: usize::MAX,
        record_bytes: usize::MAX,
        field_bytes: usize::MAX,
    };
}

/// The cause of a refusal.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Kind {
    /// A control byte is invalid or conflicts with another control.
    Dialect,
    /// The stream starts with a forbidden byte order mark.
    Mark,
    /// Invalid UTF-8.
    Utf8,
    /// A quote in bare text, an unclosed quote, or text after a closing quote.
    Quote,
    /// A disallowed record ending.
    Ending,
    /// Wrong field count.
    Width,
    /// Too many records.
    Records,
    /// Too many fields in this record.
    Fields,
    /// Record spelling too long.
    RecordBytes,
    /// The cumulative input length would overflow a byte position.
    InputBytes,
    /// Field spelling too long.
    FieldBytes,
    /// No unambiguous spelling exists for this choice of value and quoting.
    Spelling,
    /// Caller storage is too small.
    Space {
        /// Required buffer length in bytes.
        needed: usize,
    },
    /// No field can follow an unterminated final field.
    Finished,
    /// The caller requested a stop.
    Cancelled,
}

/// A failure at a zero-based byte offset in the original input. For writing
/// and unescaping, the offset is the first unavailable position in the
/// destination or zero for an invalid request.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Error {
    /// The rejected condition or exhausted quantity.
    pub kind: Kind,
    /// Position in bytes.
    pub offset: usize,
}

impl Error {
    const fn at(kind: Kind, offset: usize) -> Self {
        Self { kind, offset }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "delimited text at byte {}: {:?}", self.offset, self.kind)
    }
}

impl core::error::Error for Error {}

impl StructuredError for Error {
    fn visit<'error>(&'error self, visitor: &mut dyn ErrorVisitor<'error>) {
        visitor.variant(match self.kind {
            Kind::Dialect => "delimited-dialect",
            Kind::Mark => "delimited-mark",
            Kind::Utf8 => "delimited-utf8",
            Kind::Quote => "delimited-quote",
            Kind::Ending => "delimited-ending",
            Kind::Width => "delimited-width",
            Kind::Records => "delimited-records",
            Kind::Fields => "delimited-fields",
            Kind::RecordBytes => "delimited-record-bytes",
            Kind::InputBytes => "delimited-input-bytes",
            Kind::FieldBytes => "delimited-field-bytes",
            Kind::Spelling => "delimited-spelling",
            Kind::Space { .. } => "delimited-space",
            Kind::Finished => "delimited-finished",
            Kind::Cancelled => "delimited-cancelled",
        });
        visitor.value(Some("offset"), ErrorValue::ByteCount(self.offset as u128));
        if let Kind::Space { needed } = self.kind {
            visitor.value(Some("needed"), ErrorValue::ByteCount(needed as u128));
        }
    }
}
