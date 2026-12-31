// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Validate JSON and emit deterministic text. The reader accepts one UTF-8
//! document. The writer accepts either encoded input or a sequence of events.
#![forbid(unsafe_code)]
#![no_std]

extern crate alloc;
#[cfg(all(feature = "std", not(target_family = "wasm")))]
extern crate std;

use alloc::{borrow::Cow, string::String, vec::Vec};
use core::fmt;
use thin_rust_error::{ErrorValue, ErrorVisitor, StructuredError};

mod compare;
mod controls;
mod read;
mod stack;
mod stream;
mod string;
mod write;
pub use compare::first_difference;
pub use controls::{escape_controls_into, escape_controls_pieces};
pub use read::{Located, RawEvent, RawLocated, RawText, Reader, validate, validate_str};
pub use stream::{Fragment, FragmentReader, JsonLines, StreamReader};
pub use string::{
    AccountedError, escape_into, escape_pieces, unescape_into, unescape_into_with_memory,
    unescape_with_memory,
};
pub use write::{Formatter, Writer};

/// Inclusive limits. Stack storage grows with depth. No limit depends on
/// host call stack size. The default is suitable for small documents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Bytes per encoded input document.
    pub input: usize,
    /// Bytes appended by one writer.
    pub output: usize,
    /// Simultaneously open objects and arrays.
    pub depth: usize,
    /// Maximum bytes per decoded escape buffer and, separately, for live
    /// sorting records, key bytes and the object being reordered together.
    /// Counts used bytes, excluding spare allocator capacity.
    pub work: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            input: 8 << 20,
            output: 16 << 20,
            depth: 128,
            work: 16 << 20,
        }
    }
}

/// Representation for one document.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Keep input order. Preserve duplicates unless unique keys are requested.
    #[default]
    Ordered,
    /// Sort each object by decoded key and refuse duplicate keys.
    Sorted,
    /// Validate encoded input and copy its bytes, including whitespace.
    Exact,
}

/// Formatting and resource choices for one operation.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Options<'a> {
    /// Output representation.
    pub mode: Mode,
    /// Replace every value with one of these decoded property names by
    /// the JSON string `"[redacted]"`. Exact mode rejects this option.
    pub redact: &'a [&'a str],
    /// Resource ceilings.
    pub limits: Limits,
}

impl Options<'_> {
    /// Sort object members recursively while preserving array order.
    #[must_use]
    pub fn sorted() -> Self {
        Self {
            mode: Mode::Sorted,
            ..Self::default()
        }
    }

    /// Validate without changing the encoded text.
    #[must_use]
    pub fn exact() -> Self {
        Self {
            mode: Mode::Exact,
            ..Self::default()
        }
    }
}

/// Cause of a rejected document or event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Kind {
    /// Invalid JSON grammar, event order, escape or Unicode scalar.
    Syntax,
    /// The byte input is not UTF-8.
    Utf8,
    /// Object keys decode to the same string under a uniqueness policy.
    Duplicate,
    /// An exact representation requires unmodified encoded input.
    Exact,
    /// Encoded source too large.
    Input,
    /// A streamed token exceeds its encoded byte limit.
    Token,
    /// A policy requiring complete names cannot process a fragmented key.
    Fragment,
    /// Output too large.
    Output,
    /// Too many open containers.
    Depth,
    /// The allocator refused a buffer reservation.
    Allocation,
    /// The host could not start a JSON Lines worker.
    Worker,
    /// Insufficient scratch space.
    Work,
}

/// A reader reports a byte position in the input. A writer reports a
/// position relative to the start of the emitted document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Error {
    /// Reason for refusal.
    pub kind: Kind,
    /// Zero-based byte position.
    pub offset: usize,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "JSON at byte {}: {:?}", self.offset, self.kind)
    }
}

impl core::error::Error for Error {}

impl StructuredError for Error {
    fn visit<'a>(&'a self, visitor: &mut dyn ErrorVisitor<'a>) {
        visitor.variant(match self.kind {
            Kind::Syntax => "json-syntax",
            Kind::Utf8 => "json-utf8",
            Kind::Duplicate => "json-duplicate",
            Kind::Exact => "json-exact",
            Kind::Input => "json-input",
            Kind::Fragment => "json-fragment",
            Kind::Token => "json-token",
            Kind::Output => "json-output",
            Kind::Depth => "json-depth",
            Kind::Allocation => "json-allocation",
            Kind::Worker => "json-worker",
            Kind::Work => "json-work",
        });
        visitor.value(Some("offset"), ErrorValue::ByteCount(self.offset as u128));
    }
}

/// One token in a document. Strings and keys contain decoded text.
/// Numbers retain their original spelling.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event<'a> {
    /// Begin a sequence of key and value pairs.
    BeginObject,
    /// End an object.
    EndObject,
    /// Property name. Its value follows.
    Key(Cow<'a, str>),
    /// Begin a sequence of values.
    BeginArray,
    /// End an array.
    EndArray,
    /// Text value.
    String(Cow<'a, str>),
    /// A complete JSON number.
    Number(&'a str),
    /// A truth value.
    Bool(bool),
    /// Absence of a value.
    Null,
}

/// Emit one JSON value. Text and byte inputs contain encoded JSON.
/// To emit a plain string value, send [`Event::String`].
pub trait Json {
    /// Write exactly one value. Return the first writer error immediately.
    ///
    /// # Errors
    /// Return a validation or resource error on failure.
    fn write_json(&self, writer: &mut Writer<'_, '_>) -> Result<(), Error>;
}

impl<T: Json + ?Sized> Json for &T {
    fn write_json(&self, writer: &mut Writer<'_, '_>) -> Result<(), Error> {
        (*self).write_json(writer)
    }
}

impl Json for str {
    fn write_json(&self, writer: &mut Writer<'_, '_>) -> Result<(), Error> {
        writer.text(self)
    }
}

impl Json for String {
    fn write_json(&self, writer: &mut Writer<'_, '_>) -> Result<(), Error> {
        self.as_str().write_json(writer)
    }
}

impl Json for [u8] {
    fn write_json(&self, writer: &mut Writer<'_, '_>) -> Result<(), Error> {
        writer.raw(self)
    }
}

impl<const N: usize> Json for [u8; N] {
    fn write_json(&self, writer: &mut Writer<'_, '_>) -> Result<(), Error> {
        writer.raw(self)
    }
}

impl Json for Vec<u8> {
    fn write_json(&self, writer: &mut Writer<'_, '_>) -> Result<(), Error> {
        writer.raw(self)
    }
}

impl Json for [Event<'_>] {
    fn write_json(&self, writer: &mut Writer<'_, '_>) -> Result<(), Error> {
        for event in self {
            writer.event(event)?;
        }
        Ok(())
    }
}

/// Format one document, leaving off the trailing newline in pretty modes.
///
/// # Errors
/// Refuse invalid documents, incompatible options or exhausted limits.
pub fn format(value: &(impl Json + ?Sized), options: Options<'_>) -> Result<String, Error> {
    let mut out = String::new();
    format_into(value, options, &mut out)?;
    Ok(out)
}

/// Append one formatted document. Restore the original text on failure.
///
/// # Errors
/// Refuse invalid documents, incompatible options or exhausted limits.
pub fn format_into(
    value: &(impl Json + ?Sized),
    options: Options<'_>,
    out: &mut String,
) -> Result<(), Error> {
    Formatter::default().format_into(value, options, out)
}

#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeExamples;
