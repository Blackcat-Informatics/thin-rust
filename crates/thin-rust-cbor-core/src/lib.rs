// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Read and write one CBOR data item (RFC 8949) as a sequence of events.
//!
//! [`Reader`] borrows every string from the input and checks well-formedness,
//! UTF-8, repeated map keys and the content of tags 2 and 3. [`Writer`] takes
//! the same events. [`Profile`] selects among any valid encoding, the
//! deterministic encoding of section 4.2.1 and every well-formed item.
//! Memory follows the bytes that are present, never a declared length, and no
//! nesting of the data grows the call stack.
//!
//! # Events
//!
//! An array yields its items between its begin event and [`Event::End`], a map
//! yields key, value, key, value in the order of the input, and an indefinite
//! string yields its chunks. [`Event::Tag`] applies to the item after it and
//! has no end of its own. Delivered events are unconfirmed until the reader
//! returns `Ok(None)` or [`Reader::finish`] succeeds.
//!
//! # Equal keys
//!
//! Keys are compared by value at any depth. The width of a head, chunks and
//! definite or indefinite length do not count. `-0.0` equals `0.0`, and two
//! NaNs are equal when their signs and extended significands agree. Tags 2 and 3 compare as numbers
//! with each other and with integers. An integer never equals a float, and
//! another tagged item never equals its content.
//!
//! # Points the contract leaves open
//!
//! - [`Reader::validity`] gives `Some(Ok(()))` for a complete item in the
//!   general and deterministic profiles, which refuse an invalid one earlier.
//! - The verdict of the structural profile exists only for a complete item.
//!   Bytes after an invalid item give [`Kind::Trailing`] from
//!   [`Reader::finish`], and not the verdict.
//! - [`Reader::position`] does not move for an event that is refused.
//! - `End` directly after tag 2 or 3 is [`Kind::Order`], as after any tag.
//! - For the measured length of a deterministic writer, an item of an
//!   indefinite array counts from its first event, a tag included, and a pair
//!   of an indefinite map counts from the first event of its value.
//! - A writer offset beyond `usize` is `usize::MAX`.

#![forbid(unsafe_code)]
#![no_std]

#[cfg(test)]
extern crate alloc;
pub mod storage;
pub use storage::{Fixed, Storage};

use core::fmt;
use thin_rust_error::{ErrorValue, ErrorVisitor, StructuredError};

mod float;
mod fragment;
pub use fragment::{Fragment, Fragments};
mod form;
mod head;
mod read;
mod track;
mod write;
pub use float::Float;
pub use read::{Decoder, Item, Reader, Sequence, Status, StreamError};
pub use write::{Encoder, SendError, Writer};

/// Equality of NaNs in map keys, including values inside compound keys.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NaNKeyPolicy {
    /// Compare the sign and extended significand under RFC 8949 erratum 8589.
    #[default]
    Signed,
    /// Compare only the extended significand for compatibility with older records.
    IgnoreSign,
}

/// Compiles the examples of the README as documentation tests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeExamples;

/// One step of a data item.
///
/// The enum is exhaustive: RFC 8949 defines no further kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event<'a> {
    /// An unsigned integer.
    Unsigned(u64),
    /// A negative integer. The argument `n` stands for the value `-1 - n`.
    Negative(u64),
    /// A whole byte string, or one chunk of an indefinite one.
    Bytes(&'a [u8]),
    /// A whole text string, or one chunk of an indefinite one.
    Text(&'a str),
    /// Open a byte string of indefinite length.
    BeginBytes,
    /// Open a text string of indefinite length.
    BeginText,
    /// Open an array with its number of items, or of indefinite length.
    BeginArray(Option<u64>),
    /// Open a map with its number of pairs, or of indefinite length.
    BeginMap(Option<u64>),
    /// Close the innermost open string, array or map.
    End,
    /// A tag number that applies to the item that follows.
    Tag(u64),
    /// False or true.
    Bool(bool),
    /// Null.
    Null,
    /// Undefined.
    Undefined,
    /// A simple value without an event of its own: 0 to 19 and 32 to 255.
    Simple(u8),
    /// A floating-point value of any width.
    Float(Float),
}

/// The argument size of a head.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Width {
    /// The shortest that holds the value. From a reader, a head without an
    /// argument.
    #[default]
    Preferred,
    /// In the initial byte.
    Immediate,
    /// In one following byte.
    One,
    /// In two following bytes. A half-precision float.
    Two,
    /// In four following bytes. A single-precision float.
    Four,
    /// In eight following bytes. A double-precision float.
    Eight,
}

/// An event with its place in the input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Located<'a> {
    /// The event.
    pub event: Event<'a>,
    /// First byte of the head, or of the break.
    pub start: usize,
    /// One past the last byte. A definite string includes its content. The end
    /// of a definite array or map has an empty range.
    pub end: usize,
    /// The argument size that the head used.
    pub width: Width,
}

/// Which encodings to accept or to write.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Profile {
    /// Read any valid encoding. Write shortest heads, and keep lengths, order
    /// and chunks as given.
    #[default]
    General,
    /// Pass every well-formed item with UTF-8 text, repeated keys and wrong
    /// content of tags 2 and 3 included. A separate verdict states validity.
    Structural,
    /// Read and write only the encoding of RFC 8949 section 4.2.1, with
    /// numbers under tags 2 and 3 in their shortest form.
    Deterministic,
}

/// Inclusive limits. No limit depends on the size of the call stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Bytes of one encoded input.
    pub input: usize,
    /// Bytes appended by one writer.
    pub output: usize,
    /// Arrays, maps and tags that are open together.
    pub depth: usize,
    /// Storage for the keys of the open maps: 16 bytes for each key and the
    /// length of its deterministic encoding.
    pub work: usize,
}

impl Limits {
    const DEFAULT: Self = Self {
        input: 8 << 20,
        output: 16 << 20,
        depth: 128,
        work: 16 << 20,
    };
}

impl Default for Limits {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// The encoding and the resources of one operation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Options {
    /// Encodings to accept or to write.
    pub profile: Profile,
    /// Resource ceilings.
    pub limits: Limits,
}

/// Cause of a refusal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Kind {
    /// The input ends before the item is complete.
    Truncated,
    /// Bytes follow the item.
    Trailing,
    /// Reserved additional information.
    Additional,
    /// A simple value below 32 in two bytes, or 20 to 31 in
    /// [`Event::Simple`].
    Simple,
    /// Something other than a definite string of the same type inside an
    /// indefinite string.
    Chunk,
    /// A break where an item is required.
    Break,
    /// Text that is not UTF-8.
    Utf8,
    /// Tag 2 or 3 over something other than a byte string.
    TagContent,
    /// Two equal keys in one map.
    Duplicate,
    /// Deterministic profile: a head that is not the shortest.
    NonShortest,
    /// Deterministic profile: a float that a shorter width preserves.
    FloatWidth,
    /// Deterministic profile: an indefinite length.
    Indefinite,
    /// Deterministic profile: a key that sorts before an earlier one.
    KeyOrder,
    /// Deterministic profile: a number under tag 2 or 3 with a leading zero
    /// byte or in eight bytes or fewer.
    Bignum,
    /// Writer: an event that cannot stand here, or an unfinished item.
    Order,
    /// Writer: a width that the event or the profile does not admit.
    Width,
    /// More input than [`Limits::input`].
    Input,
    /// More output than [`Limits::output`].
    Output,
    /// More nesting than [`Limits::depth`].
    Depth,
    /// More key storage than [`Limits::work`].
    Work,
    /// A value does not have the requested type or representation.
    Type,
    /// A value is outside the destination range.
    Range,
    /// Fixed scratch storage is full.
    Workspace,
    /// The allocator refused memory.
    Allocation,
}

/// A refusal and its place.
///
/// A reader offset is a position in the input. A writer offset is the position
/// that the refused event or key has in the encoding of the events in the order
/// and widths given, also where the writer reorders them. For
/// [`Kind::Input`] and [`Kind::Output`] it is the bound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Error {
    /// Reason for the refusal.
    pub kind: Kind,
    /// Zero-based byte position.
    pub offset: usize,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "CBOR at byte {}: {:?}", self.offset, self.kind)
    }
}

impl core::error::Error for Error {}

impl StructuredError for Error {
    fn visit<'a>(&'a self, visitor: &mut dyn ErrorVisitor<'a>) {
        visitor.variant(match self.kind {
            Kind::Truncated => "cbor-truncated",
            Kind::Trailing => "cbor-trailing",
            Kind::Additional => "cbor-additional",
            Kind::Simple => "cbor-simple",
            Kind::Chunk => "cbor-chunk",
            Kind::Break => "cbor-break",
            Kind::Utf8 => "cbor-utf8",
            Kind::TagContent => "cbor-tag-content",
            Kind::Duplicate => "cbor-duplicate",
            Kind::NonShortest => "cbor-non-shortest",
            Kind::FloatWidth => "cbor-float-width",
            Kind::Indefinite => "cbor-indefinite",
            Kind::KeyOrder => "cbor-key-order",
            Kind::Bignum => "cbor-bignum",
            Kind::Order => "cbor-order",
            Kind::Width => "cbor-width",
            Kind::Input => "cbor-input",
            Kind::Output => "cbor-output",
            Kind::Depth => "cbor-depth",
            Kind::Work => "cbor-work",
            Kind::Type => "cbor-type",
            Kind::Range => "cbor-range",
            Kind::Workspace => "cbor-workspace",
            Kind::Allocation => "cbor-allocation",
        });
        visitor.value(Some("offset"), ErrorValue::ByteCount(self.offset as u128));
    }
}

/// Physical preparation bounds. These counts apply to simultaneous live
/// records across open containers, independently of the logical [`Limits`].
#[derive(Clone, Copy, Debug, Default)]
pub struct Workspace {
    /// Entries per nesting stack.
    pub depth: usize,
    /// Key, pair, tree and sort records per store.
    pub keys: usize,
    /// Total hash slots across open maps.
    pub slots: usize,
    /// Bytes of normalized keys.
    pub normalized: usize,
    /// Bytes to reorder one map, per sort buffer.
    pub sorting: usize,
}

fn preparation(kind: Kind) -> Error {
    Error { kind, offset: 0 }
}
