// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use core::fmt;
use thin_rust_error::{ErrorValue, ErrorVisitor, StructuredError};

/// The cause of a refusal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Kind {
    /// The order of events does not allow this one.
    Order,
    /// [`Writer::finish`](crate::Writer::finish) came inside a document.
    Incomplete,
    /// The named style cannot spell the value at this place.
    Style,
    /// A block collection inside a flow collection.
    Layout,
    /// The tag is empty or is neither `!`, a local tag nor a URI.
    Tag,
    /// The anchor is empty or has a character that no anchor admits.
    Anchor,
    /// No earlier node of the document has the anchor.
    Alias,
    /// The output is over [`Limits::output`](crate::Limits::output), given here.
    Output(u64),
    /// The open collections are over [`Limits::depth`](crate::Limits::depth), given here.
    Depth(u64),
    /// The anchors are over [`Limits::retained`](crate::Limits::retained), given here.
    Retained(u64),
    /// The allocator refused storage.
    Allocation,
}

/// The refusal of a [`Writer`](crate::Writer).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Error {
    /// The cause.
    pub kind: Kind,
    /// The bytes written before the refused event, drained bytes included.
    pub offset: u64,
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Order => f.write_str("event out of order"),
            Self::Incomplete => f.write_str("incomplete document"),
            Self::Style => f.write_str("the style cannot spell this value here"),
            Self::Layout => f.write_str("block collection inside a flow collection"),
            Self::Tag => f.write_str("invalid tag"),
            Self::Anchor => f.write_str("invalid anchor"),
            Self::Alias => f.write_str("alias without an earlier anchor"),
            Self::Output(limit) => write!(f, "output over the limit of {limit} bytes"),
            Self::Depth(limit) => write!(f, "depth over the limit of {limit}"),
            Self::Retained(limit) => write!(f, "anchors over the limit of {limit} bytes"),
            Self::Allocation => f.write_str("allocation refused"),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "YAML output at byte {}: {}", self.offset, self.kind)
    }
}

impl core::error::Error for Error {}

impl StructuredError for Error {
    fn visit<'a>(&'a self, visitor: &mut dyn ErrorVisitor<'a>) {
        let (code, limit) = match self.kind {
            Kind::Order => ("yaml-order", None),
            Kind::Incomplete => ("yaml-incomplete", None),
            Kind::Style => ("yaml-style", None),
            Kind::Layout => ("yaml-layout", None),
            Kind::Tag => ("yaml-tag", None),
            Kind::Anchor => ("yaml-anchor", None),
            Kind::Alias => ("yaml-alias", None),
            Kind::Output(limit) => ("yaml-output", Some(ErrorValue::ByteCount(limit.into()))),
            Kind::Depth(limit) => ("yaml-depth", Some(ErrorValue::Unsigned(limit.into()))),
            Kind::Retained(limit) => ("yaml-retained", Some(ErrorValue::ByteCount(limit.into()))),
            Kind::Allocation => ("yaml-allocation", None),
        };
        visitor.variant(code);
        let offset = Some(ErrorValue::ByteCount(self.offset.into()));
        for (name, value) in [("limit", limit), ("offset", offset)] {
            if let Some(value) = value
                && !visitor.is_stopped()
            {
                visitor.value(Some(name), value);
            }
        }
    }
}
