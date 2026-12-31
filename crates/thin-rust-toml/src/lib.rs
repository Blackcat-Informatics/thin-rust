// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Read a TOML 1.1 document as events that borrow from it, and write events as
//! a TOML document in one fixed layout.
//!
//! [`Reader`] gives one [`Located`] event for each call, with its byte range.
//! It checks the whole of TOML: spelling, integer range, and the rules on keys
//! and tables. [`Writer`] takes [`Event`] values from any source and applies the
//! same checks. There is no document tree, and numbers and dates stay source
//! text. The caller sets each limit: none has a default.
#![forbid(unsafe_code)]
#![no_std]

extern crate alloc;

mod error;
mod read;
mod scan;
mod spell;
mod tables;
mod work;
mod write;

pub use error::{Kind, Limit, Place, ReadError, WriteError};
pub use read::{Located, ReadLimits, ReadScratch, Reader};
pub use spell::{push_key, push_string};
pub use write::{WriteLimits, WriteScratch, Writer};

/// One part of a document.
///
/// A header is [`TableHeader`](Self::TableHeader) or
/// [`ArrayTableHeader`](Self::ArrayTableHeader), one or more
/// [`KeySegment`](Self::KeySegment) and [`HeaderEnd`](Self::HeaderEnd). A pair is
/// [`KeyValue`](Self::KeyValue), one or more segments and one value. A value is
/// one [`Scalar`](Self::Scalar), an array of values between its two events, or
/// an inline table of pairs between its two events. A comment stands between
/// statements, or between the parts of an array or an inline table, and never
/// inside a header or between a key and its value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event<'a> {
    /// A comment from its `#` to before the newline or the end of the document.
    Comment(&'a str),
    /// The start of a `[table]` header.
    TableHeader,
    /// The start of a `[[table]]` header.
    ArrayTableHeader,
    /// The end of a header of either form.
    HeaderEnd,
    /// The start of a key and its value.
    KeyValue,
    /// One part of the key of a header or a pair.
    KeySegment {
        /// How the segment is spelled.
        form: Form,
        /// The segment as spelled, with its quotes.
        source: &'a str,
    },
    /// The `[` of an array.
    ArrayStart,
    /// The `]` of an array.
    ArrayEnd,
    /// The `{` of an inline table.
    InlineTableStart,
    /// The `}` of an inline table.
    InlineTableEnd,
    /// A value that holds no other value.
    Scalar {
        /// The type of the value and, for a string, its spelling.
        kind: ScalarKind,
        /// The value as spelled, with the delimiters of a string.
        source: &'a str,
    },
}

/// The spelling of a key segment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    /// ASCII letters, digits, `-` and `_` without quotes.
    Bare,
    /// A basic string on one line, in quotation marks.
    Basic,
    /// A literal string on one line, in apostrophes.
    Literal,
}

/// The type of a scalar. Each of the four string spellings is a kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScalarKind {
    /// A string in quotation marks.
    BasicString,
    /// A string between two runs of three quotation marks.
    MultiLineBasicString,
    /// A string in apostrophes.
    LiteralString,
    /// A string between two runs of three apostrophes.
    MultiLineLiteralString,
    /// An integer in decimal, hexadecimal, octal or binary. Its value fits an
    /// `i64`.
    Integer,
    /// A number with a fraction or an exponent, an infinity or not a number.
    Float,
    /// `true` or `false`.
    Boolean,
    /// A date and a time with an offset from UTC.
    OffsetDateTime,
    /// A date and a time without an offset.
    LocalDateTime,
    /// A date alone.
    LocalDate,
    /// A time of day alone.
    LocalTime,
}

#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeExamples;
