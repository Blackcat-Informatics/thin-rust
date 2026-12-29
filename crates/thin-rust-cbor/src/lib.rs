// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Read one CBOR data item (RFC 8949) as a sequence of events and write
//! events as deterministic CBOR or as they were read. The caller builds its own values: the
//! crate has no value tree. It sets every limit: the crate has no default.
#![forbid(unsafe_code)]
#![no_std]

extern crate alloc;

use core::fmt;
use thin_rust_error::{ErrorValue, ErrorVisitor, StructuredError};

mod float;
mod head;
mod nesting;
mod read;
mod write;
pub use float::Float;
pub use read::{Located, Reader};
pub use write::Writer;

/// Inclusive limits for one reader or writer. There is no default, so that a
/// caller states each one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Bytes of encoded input. A writer has no input and ignores it.
    pub input: usize,
    /// Bytes appended by one writer. A reader has no output and ignores it.
    pub output: usize,
    /// Arrays and maps open at the same time, empty ones included. A tag opens
    /// nothing.
    pub depth: usize,
    /// Content bytes of one byte string, text string or bignum. The chunks of
    /// an indefinite-length string count together. A deterministic writer does
    /// not count the leading zeros of a bignum, which it drops.
    pub string: usize,
    /// Events of one document. Every item is an event, empty ones included. The
    /// chunks of an indefinite-length string make no event, so [`Limits::input`]
    /// bounds them.
    pub events: u64,
}

/// The encodings that a reader accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Accept indefinite lengths, heads and floats longer than necessary,
    /// bignums that fit an ordinary integer, tags 2 and 3 over other items, and
    /// map keys in any order or repeated. Keep the order of the input.
    Lax,
    /// Accept the core deterministic encoding of RFC 8949, section 4.2.1, alone.
    Deterministic,
}

/// What one reader accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Policy<'a> {
    /// The accepted encodings.
    pub mode: Mode,
    /// The tag numbers to report as [`Event::Tag`]. Every other tag is refused.
    /// Tags 2 and 3 over a byte string are always read as [`Event::Bignum`],
    /// listed or not. Over another item they are ordinary tags and need listing.
    pub tags: &'a [u64],
}

/// One token of a document.
///
/// An array or a map of a stated length ends after its last item, without an
/// event. In a map each key is followed by its value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event<'a> {
    /// The integer `n`.
    Unsigned(u64),
    /// The integer `-1 - n`.
    Negative(u64),
    /// An integer under tag 2 or 3. The digits are the bytes of `n`, most
    /// significant first.
    Bignum {
        /// The value is `-1 - n` when true and `n` when false.
        negative: bool,
        /// The bytes of `n`. A lax reader keeps leading zeros.
        digits: &'a [u8],
    },
    /// A whole byte string.
    Bytes(&'a [u8]),
    /// A whole text string.
    Text(&'a str),
    /// A floating-point number with its exact bits.
    Float(Float),
    /// A truth value.
    Bool(bool),
    /// The value null.
    Null,
    /// The value undefined.
    Undefined,
    /// A simple value without a meaning in RFC 8949: 0 to 19 or 32 to 255.
    /// The writer encodes 20 to 23 as the values that they name, so
    /// `Simple(20)` reads back as [`Event::Bool`] with `false`.
    Simple(u8),
    /// A tag number that the policy admits, with the tagged item after it. A
    /// lax reader reports tag 2 or 3 this way when it encloses an item other
    /// than a byte string, which is well-formed but not a bignum.
    Tag(u64),
    /// Begin an array of this many items, or of an indefinite length.
    ///
    /// The number is a claim of the input. Do not reserve storage from it
    /// without a bound of your own.
    BeginArray(Option<u64>),
    /// Begin a map of this many pairs, or of an indefinite length. The number
    /// is a claim of the input, as in [`Self::BeginArray`].
    BeginMap(Option<u64>),
    /// End the innermost array or map of an indefinite length.
    End,
}

/// The cause of a refusal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Kind {
    /// The input, or the sequence of written events, ends before the item is
    /// complete.
    Truncated,
    /// Something follows the complete item.
    Trailing,
    /// RFC 8949 reserves this encoding or simple value.
    Reserved,
    /// A break where no indefinite-length array or map can end.
    Break,
    /// A chunk is not a definite-length string of the type of its string.
    Chunk,
    /// A text string or one of its chunks is not UTF-8.
    Utf8,
    /// The policy does not admit this tag number.
    Tag,
    /// A deterministic reader refused tag 2 or 3 over an item that is not a
    /// byte string, at the tag's own offset and before it read that item. A
    /// deterministic writer also refuses [`Event::Tag`] with number 2 or 3.
    Bignum,
    /// A deterministic head is longer than necessary.
    Head,
    /// Deterministic CBOR has no indefinite lengths. A deterministic writer also
    /// refuses [`Event::End`] with this cause.
    Indefinite,
    /// A shorter float holds the same deterministic value.
    Float,
    /// A deterministic bignum has a leading zero or fits an ordinary integer.
    Integer,
    /// A deterministic map key sorts before the key that precedes it.
    KeyOrder,
    /// A deterministic map key repeats the key that precedes it.
    DuplicateKey,
    /// More than [`Limits::input`].
    Input,
    /// More than [`Limits::output`].
    Output,
    /// More than [`Limits::depth`].
    Depth,
    /// More than [`Limits::string`].
    String,
    /// More than [`Limits::events`].
    Events,
    /// The allocator refused a reservation.
    Allocation,
}

/// A refusal and its place. A reader counts from the start of the input and a
/// writer from the start of its document.
///
/// The offset is that of the refused item, with these exceptions. It is the end
/// of the input for [`Kind::Truncated`], the first byte that is not valid for
/// [`Kind::Utf8`], the first byte over the limit for [`Kind::Input`], the
/// start of the chunk for [`Kind::Chunk`] and the start of the key for
/// [`Kind::KeyOrder`] and [`Kind::DuplicateKey`]. A fault in the head of a
/// chunk or of the digits of a bignum has the offset of that head.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Error {
    /// Reason for refusal.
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
            Kind::Reserved => "cbor-reserved",
            Kind::Break => "cbor-break",
            Kind::Chunk => "cbor-chunk",
            Kind::Utf8 => "cbor-utf8",
            Kind::Tag => "cbor-tag",
            Kind::Bignum => "cbor-bignum",
            Kind::Head => "cbor-head",
            Kind::Indefinite => "cbor-indefinite",
            Kind::Float => "cbor-float",
            Kind::Integer => "cbor-integer",
            Kind::KeyOrder => "cbor-key-order",
            Kind::DuplicateKey => "cbor-duplicate-key",
            Kind::Input => "cbor-input",
            Kind::Output => "cbor-output",
            Kind::Depth => "cbor-depth",
            Kind::String => "cbor-string",
            Kind::Events => "cbor-events",
            Kind::Allocation => "cbor-allocation",
        });
        visitor.value(Some("offset"), ErrorValue::ByteCount(self.offset as u128));
    }
}

const fn refuse<T>(kind: Kind, offset: usize) -> Result<T, Error> {
    Err(Error { kind, offset })
}

#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeExamples;
