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

extern crate alloc;
use alloc::vec::Vec;
mod storage;
pub use storage::Grow;
pub use thin_rust_cbor_core::{
    Error, Event, Float, Fragment, Fragments, Item, Kind, Limits, Located, NaNKeyPolicy, Options,
    Profile, Status, StreamError, Width, Workspace,
};
/// Incremental sequence reader with retained storage for split items.
pub type Sequence = thin_rust_cbor_core::Sequence<Grow>;
/// Reusable validation scratch.
pub type Decoder = thin_rust_cbor_core::Decoder<Grow>;
/// Reusable encoding scratch.
pub type Encoder = thin_rust_cbor_core::Encoder<Grow>;

/// Borrow one item and grow scratch as needed.
pub type Reader<'a> = thin_rust_cbor_core::Reader<'a, Grow>;
/// Append one item with rollback on refusal.
pub type Writer<'a> = thin_rust_cbor_core::Writer<'a, Grow>;

#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeExamples;

/// Check that an input is exactly one item of the profile.
///
/// # Errors
/// Return the first refusal. In the structural profile, return the verdict on
/// an item that is well-formed and not valid.
pub fn validate(input: &[u8], options: Options) -> Result<(), Error> {
    Reader::new(input, options)?.finish()
}

/// Encode the events of one item.
///
/// # Errors
/// Return the first refusal of [`Writer`].
pub fn encode(events: &[Event<'_>], options: Options) -> Result<Vec<u8>, Error> {
    let mut out = Vec::new();
    encode_into(events, options, &mut out)?;
    Ok(out)
}

/// Append the encoding of the events of one item. A refusal restores `out`.
///
/// # Errors
/// Return the first refusal of [`Writer`].
pub fn encode_into(events: &[Event<'_>], options: Options, out: &mut Vec<u8>) -> Result<(), Error> {
    let mut writer = Writer::new(out, options);
    for event in events {
        writer.event(event)?;
    }
    writer.finish()
}

/// Transcode one complete item without collecting events. General output
/// preserves widths. Deterministic output normalizes all events.
///
/// # Errors
/// Restore the original destination length on any reader or writer refusal.
pub fn transcode_into(
    input: &[u8],
    read: Options,
    write: Options,
    out: &mut Vec<u8>,
) -> Result<(), Error> {
    Decoder::default()
        .transcode(input, read, &mut Encoder::default(), write, out)
        .map(|_| ())
}

pub use thin_rust_cbor_core::SendError;

/// Forward one encoded item in borrowed pieces as it passes the reader.
/// Use the deterministic profile for already sorted, definite records.
/// Each write is provisional until this call succeeds.
///
/// # Errors
/// Stop at the first reader refusal, output bound or sink failure.
pub fn forward<E>(
    input: &[u8],
    options: Options,
    mut send: impl FnMut(&[u8]) -> Result<(), E>,
) -> Result<(), SendError<E>> {
    let mut reader = Reader::new(input, options).map_err(SendError::Wire)?;
    while let Some(part) = reader.next_located().map_err(SendError::Wire)? {
        if part.end > options.limits.output {
            return Err(SendError::Wire(Error {
                kind: Kind::Output,
                offset: options.limits.output,
            }));
        }
        if part.end > part.start {
            send(&input[part.start..part.end]).map_err(SendError::Sink)?;
        }
    }
    reader.finish().map_err(SendError::Wire)
}

/// Transcode and validate an entire item before making a single sink call.
/// The caller retains the scratch capacity. The sink controls atomic publication.
///
/// # Errors
/// On a wire refusal the sink receives no bytes. Return any sink failure.
pub fn staged<E>(
    input: &[u8],
    read: Options,
    write: Options,
    scratch: &mut Vec<u8>,
    send: impl FnOnce(&[u8]) -> Result<(), E>,
) -> Result<(), SendError<E>> {
    scratch.clear();
    transcode_into(input, read, write, scratch).map_err(SendError::Wire)?;
    send(scratch).map_err(SendError::Sink)
}
