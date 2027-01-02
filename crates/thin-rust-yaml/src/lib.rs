// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Write events as YAML 1.2 documents in block or flow layout.
//!
//! [`Writer`] takes one [`Event`] after another and appends the text to a string
//! of the caller. There is no document tree. The caller marks each scalar as text
//! or as a value for the schema of the reader, and sets every limit.
//!
//! The rules are those of the [YAML 1.2.2 specification](https://yaml.org/spec/1.2.2/).
//! Numbers in brackets in the source are its productions.
#![forbid(unsafe_code)]
#![no_std]

extern crate alloc;

mod error;
mod nest;
mod resolve;
mod scalar;
mod spell;
mod write;

pub use error::{Error, Kind};
pub use write::{Limits, Workspace, Writer};

/// One step of a YAML stream.
///
/// A stream is zero or more documents. A document is
/// [`DocumentStart`](Self::DocumentStart), one node and
/// [`DocumentEnd`](Self::DocumentEnd). A node is a [`Scalar`](Self::Scalar), an
/// [`Alias`](Self::Alias), or a collection between its start and its end. The nodes of a
/// mapping alternate: key, value, key, value. A key may be a collection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Event<'a> {
    /// The start of a document.
    DocumentStart {
        /// Ask for the marker `---`. A writer also adds it where the grammar needs it.
        explicit: bool,
    },
    /// The end of a document.
    DocumentEnd {
        /// Ask for the marker `...`.
        explicit: bool,
    },
    /// The start of a sequence.
    SequenceStart {
        /// The anchor and the tag.
        properties: Properties<'a>,
        /// Block or flow.
        layout: Layout,
    },
    /// The end of the innermost collection, which is a sequence.
    SequenceEnd,
    /// The start of a mapping.
    MappingStart {
        /// The anchor and the tag.
        properties: Properties<'a>,
        /// Block or flow.
        layout: Layout,
    },
    /// The end of the innermost collection, which is a mapping.
    MappingEnd,
    /// A node that holds no other node.
    Scalar {
        /// The anchor and the tag.
        properties: Properties<'a>,
        /// The decoded text. Its line breaks are LF.
        value: &'a str,
        /// How the text is spelled.
        style: Style,
    },
    /// A reference to the latest earlier anchor of this name in the document.
    Alias(&'a str),
}

/// The anchor and the resolved tag of a node. Both are absent by default.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Properties<'a> {
    /// The name, without `&`.
    pub anchor: Option<&'a str>,
    /// `None` is no tag. `"!"` is the non-specific tag. `"!x"` is a local tag.
    /// Anything else is a global tag, such as `tag:yaml.org,2002:str`.
    pub tag: Option<&'a str>,
}

/// The spelling of a scalar.
///
/// Only [`Text`](Self::Text) leaves the choice to the writer. Every other style is
/// written as named or refused, and never replaced by another one.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Style {
    /// The value is a string. The writer picks a style that reads back as this string,
    /// with a reader of YAML 1.2 and with one of YAML 1.1. Text with two dots, such as
    /// `1.2.3`, stays plain: the float page of YAML 1.1 admits it as a number, and the
    /// readers that were tried take it as text.
    #[default]
    Text,
    /// The value has no quotes, and the schema of the reader gives it a type: `12`,
    /// `true` or `null`. The empty value is an empty node.
    Plain,
    /// Between apostrophes.
    SingleQuoted,
    /// Between quotation marks, with escapes. This style can spell every value.
    DoubleQuoted,
    /// A block of lines after `|`.
    Literal,
    /// A block of folded lines after `>`. The writer never breaks a line of the value.
    Folded,
}

/// The layout of a collection.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Layout {
    /// Flow inside a flow collection, and block everywhere else.
    #[default]
    Auto,
    /// One entry on each line, by indentation. An empty collection is `[]` or `{}`.
    /// This layout is refused inside a flow collection.
    Block,
    /// Between brackets or braces.
    Flow,
}

#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeExamples;
