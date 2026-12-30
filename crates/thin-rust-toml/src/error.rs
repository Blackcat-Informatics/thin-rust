// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use core::fmt;
use thin_rust_error::{ErrorValue, ErrorVisitor, StructuredError};

/// The cause of a refusal, as a [`ReadError`] or a [`WriteError`] reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The document or the sequence of events breaks the grammar of TOML or the
    /// spelling rules of a value.
    Syntax,
    /// An integer does not fit a signed integer of 64 bits.
    Range,
    /// A key or a header names something that is already defined in a way that
    /// does not admit it.
    Conflict,
    /// A count is over a limit of the caller.
    Limit {
        /// The limit.
        limit: Limit,
        /// The value that was tried:
        ///
        /// - `input_bytes`: the length of the input;
        /// - `scalar_bytes`, `depth` and `events`: the limit plus one;
        /// - `retained_bytes`: the total with the first name over the limit;
        /// - `output_bytes`: the total with the refused event.
        attempted: u64,
    },
    /// [`Writer::finish`](crate::Writer::finish) came inside a statement. A
    /// reader never gives this kind.
    Incomplete,
}

/// The name of a limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Limit {
    /// [`ReadLimits::input_bytes`](crate::ReadLimits::input_bytes).
    InputBytes,
    /// [`ReadLimits::scalar_bytes`](crate::ReadLimits::scalar_bytes).
    ScalarBytes,
    /// The `depth` of a reader or a writer.
    Depth,
    /// The `events` of a reader or a writer.
    Events,
    /// The `retained_bytes` of a reader or a writer.
    RetainedBytes,
    /// [`WriteLimits::output_bytes`](crate::WriteLimits::output_bytes).
    OutputBytes,
}

impl Limit {
    /// The name of the field that holds the limit.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::InputBytes => "input_bytes",
            Self::ScalarBytes => "scalar_bytes",
            Self::Depth => "depth",
            Self::Events => "events",
            Self::RetainedBytes => "retained_bytes",
            Self::OutputBytes => "output_bytes",
        }
    }
}

/// A line and a column, both counted from 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    /// One more than the number of newlines that end at or before the offset.
    pub line: usize,
    /// One more than the number of characters of the line that end at or before
    /// the offset. A character is a Unicode scalar value.
    pub column: usize,
}

/// The refusal of a [`Reader`](crate::Reader).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadError {
    /// The cause.
    pub kind: Kind,
    /// The zero-based byte offset in the input.
    pub offset: usize,
    /// The place of the offset. It is absent for the limit `input_bytes` alone,
    /// which is checked before the input is read.
    pub place: Option<Place>,
}

/// The refusal of a [`Writer`](crate::Writer).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WriteError {
    /// The cause.
    pub kind: Kind,
    /// The zero-based index of the refused event. For [`Kind::Incomplete`] it is
    /// the number of accepted events.
    pub index: u64,
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Syntax => f.write_str("invalid syntax"),
            Self::Range => f.write_str("integer outside 64 bits"),
            Self::Conflict => f.write_str("name already defined"),
            Self::Limit { limit, attempted } => {
                write!(f, "{attempted} is over the limit {}", limit.name())
            }
            Self::Incomplete => f.write_str("incomplete document"),
        }
    }
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "TOML at byte {}", self.offset)?;
        if let Some(Place { line, column }) = self.place {
            write!(f, ", line {line}, column {column}")?;
        }
        write!(f, ": {}", self.kind)
    }
}

impl fmt::Display for WriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "TOML event {}: {}", self.index, self.kind)
    }
}

impl core::error::Error for ReadError {}
impl core::error::Error for WriteError {}

/// Report the two fields that depend on the kind.
fn visit_limit(kind: Kind, visitor: &mut dyn ErrorVisitor<'_>) {
    let (limit, attempted) = match kind {
        Kind::Limit { limit, attempted } => (
            ErrorValue::Code(limit.name()),
            ErrorValue::Unsigned(attempted.into()),
        ),
        _ => (ErrorValue::Absent, ErrorValue::Absent),
    };
    visitor.value(Some("limit"), limit);
    visitor.value(Some("attempted"), attempted);
}

impl StructuredError for ReadError {
    fn visit<'a>(&'a self, visitor: &mut dyn ErrorVisitor<'a>) {
        visitor.variant(match self.kind {
            Kind::Syntax => "toml-read-syntax",
            Kind::Range => "toml-read-range",
            Kind::Conflict => "toml-read-conflict",
            Kind::Limit { .. } => "toml-read-limit",
            Kind::Incomplete => "toml-read-incomplete",
        });
        visitor.value(Some("offset"), ErrorValue::ByteCount(self.offset as u128));
        let count = |part: fn(Place) -> usize| {
            self.place.map_or(ErrorValue::Absent, |place| {
                ErrorValue::Unsigned(part(place) as u128)
            })
        };
        visitor.value(Some("line"), count(|place| place.line));
        visitor.value(Some("column"), count(|place| place.column));
        visit_limit(self.kind, visitor);
    }
}

impl StructuredError for WriteError {
    fn visit<'a>(&'a self, visitor: &mut dyn ErrorVisitor<'a>) {
        visitor.variant(match self.kind {
            Kind::Syntax => "toml-write-syntax",
            Kind::Range => "toml-write-range",
            Kind::Conflict => "toml-write-conflict",
            Kind::Limit { .. } => "toml-write-limit",
            Kind::Incomplete => "toml-write-incomplete",
        });
        visitor.value(Some("index"), ErrorValue::Unsigned(self.index.into()));
        visit_limit(self.kind, visitor);
    }
}
