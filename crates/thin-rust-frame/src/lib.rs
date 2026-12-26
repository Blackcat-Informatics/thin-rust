// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Length framing: fields of any length enter a hash preimage or a wire
//! encoding so that two different lists of fields never give the same bytes.
//!
//! | Operation | Items |
//! |---|---|
//! | frame a field into a buffer | `frame_le` |
//! | frame a field into a digest or any other sink | [`frame_le_with`], [`try_frame_le_with`] |
//! | frame text that is rendered on the way | [`frame_le_display_with`] |
//! | write the length alone | [`prefix`] |
//! | frame a label and a value with big-endian lengths | `frame_be_labelled`, [`frame_be_labelled_with`], [`frame_be_labelled_len`] |
//! | name a family of preimages | [`Domain`] |
//!
//! ```
//! use thin_rust_frame::frame_le_with;
//!
//! let mut split_late = Vec::new();
//! for field in [b"ab".as_slice(), b"c"] {
//!     frame_le_with(field, &mut |part| split_late.extend_from_slice(part));
//! }
//! assert_eq!(split_late, b"\x02\0\0\0\0\0\0\0ab\x01\0\0\0\0\0\0\0c");
//!
//! let mut split_early = Vec::new();
//! for field in [b"a".as_slice(), b"bc"] {
//!     frame_le_with(field, &mut |part| split_early.extend_from_slice(part));
//! }
//! assert_ne!(split_late, split_early);
//! ```
//!
//! # The bytes
//!
//! The little-endian frame of a field is its length in bytes as an unsigned
//! integer of eight bytes, the least significant first, and then the field:
//!
//! ```text
//! frame_le(field) = u64_le(len(field)) || field
//! ```
//!
//! | Field | Frame |
//! |---|---|
//! | empty | `00 00 00 00 00 00 00 00` |
//! | `ab` | `02 00 00 00 00 00 00 00 61 62` |
//! | 258 bytes `ff` | `02 01 00 00 00 00 00 00`, then 258 bytes `ff` |
//!
//! The labelled frame is a label and a value, each behind its length in the
//! other byte order, the most significant byte first:
//!
//! ```text
//! frame_be_labelled(label, value) =
//!     u64_be(len(label)) || label || u64_be(len(value)) || value
//! ```
//!
//! | Label, value | Frame |
//! |---|---|
//! | `k`, `vv` | `00 00 00 00 00 00 00 01 6b 00 00 00 00 00 00 00 02 76 76` |
//!
//! There is no terminator, padding, count of fields or version. The width of a
//! length is eight bytes on every target, also where `usize` is narrower. The
//! bytes are frozen: a stored identity depends on them, so no compatible
//! release changes one of them.
//!
//! The labelled frame exists for formats that already store it. Choose the
//! little-endian frame for a new one.
//!
//! # Why two lists never give the same bytes
//!
//! The first eight bytes of a framed list give the length of its first field,
//! that many bytes after them are the field, and what follows is the framed
//! rest of the list. So the bytes determine the list, whatever bytes the
//! fields hold. A separator cannot do this for arbitrary bytes, because a
//! field may contain it. Two different lists therefore have one digest only
//! where the digest function itself collides.
//!
//! This holds for a preimage that is one framed list, in one byte order. The
//! caller keeps it true for a larger layout:
//!
//! - A list inside a list needs its own boundary. Frame the encoded inner list
//!   as one field, or write its number of fields before it.
//! - Bytes without a frame between fields need a fixed length, or one that
//!   earlier fields determine.
//! - One digest function over two layouts needs a [`Domain`] for each, at the
//!   start of the preimage.
//!
//! # The digest function is a parameter
//!
//! The `_with` forms hand the bytes to a closure in order. Each hands over at
//! most four parts, except [`frame_le_display_with`], which hands over the
//! length and then one part for each write of the formatted value. Any digest
//! with an `update` method takes them, and the crate depends on none:
//!
//! ```
//! # struct Digest(Vec<u8>);
//! # impl Digest {
//! #     fn update(&mut self, part: &[u8]) { self.0.extend_from_slice(part); }
//! # }
//! # let mut digest = Digest(Vec::new());
//! use thin_rust_frame::{Domain, frame_le_with, prefix};
//!
//! const RECORD: Domain = Domain::new(b"example/record/v1");
//!
//! frame_le_with(RECORD.as_bytes(), &mut |part| digest.update(part));
//! frame_le_with(b"payload", &mut |part| digest.update(part));
//!
//! // A field whose bytes another writer produces, 300 of them.
//! digest.update(&prefix(300));
//! # assert_eq!(digest.0.len(), 8 + 17 + 8 + 7 + 8);
//! ```
//!
//! A trait or a dependency on one digest crate would tie a layout that needs
//! no hash to a hash. The names of domains belong to the formats that use
//! them, so the crate defines the type and no name.
//!
//! # The `std` feature
//!
//! The crate links `core` only and depends on nothing. The default feature
//! `std` adds `frame_le` and `frame_be_labelled`, which append to a `Vec`. It
//! changes no other item. Every target runs the same code, and no environment
//! variable is read.

#![forbid(unsafe_code)]
#![no_std]

#[cfg(any(feature = "std", test))]
extern crate std;

mod domain;

#[cfg(feature = "std")]
use std::vec::Vec;

use core::fmt;

pub use domain::Domain;

/// The length of a field of `len` bytes as its little-endian frame states it:
/// eight bytes, the least significant first.
///
/// Write it before a field whose bytes another writer produces, and then
/// exactly `len` bytes.
///
/// ```
/// assert_eq!(thin_rust_frame::prefix(0x0102), [2, 1, 0, 0, 0, 0, 0, 0]);
/// ```
#[inline]
#[must_use]
pub const fn prefix(len: usize) -> [u8; 8] {
    // No target has a usize wider than 64 bits, so nothing is cut off.
    (len as u64).to_le_bytes()
}

/// Appends the little-endian frame of `bytes` to `out`: its length in eight
/// bytes, then the bytes.
///
/// Allocates at most once, and not where `out` has room for `8 + bytes.len()`
/// more bytes.
///
/// ```
/// let mut out = Vec::new();
/// thin_rust_frame::frame_le(&mut out, b"ab");
/// thin_rust_frame::frame_le(&mut out, b"");
/// assert_eq!(out, b"\x02\0\0\0\0\0\0\0ab\0\0\0\0\0\0\0\0");
/// ```
///
/// # Panics
///
/// When the length of `out` would exceed `isize::MAX` bytes, as every growth
/// of a `Vec` does.
#[cfg(feature = "std")]
#[inline]
pub fn frame_le(out: &mut Vec<u8>, bytes: &[u8]) {
    out.reserve(8 + bytes.len());
    frame_le_with(bytes, &mut |part| out.extend_from_slice(part));
}

/// Hands the little-endian frame of `bytes` to `append` in two calls: the
/// length, then the bytes from where they lie.
///
/// This is the form for a digest and for storage of the caller. It allocates
/// nothing.
///
/// ```
/// use thin_rust_frame::frame_le_with;
///
/// let mut storage = [0xff; 16];
/// let mut end = 0;
/// frame_le_with(b"ab", &mut |part| {
///     storage[end..end + part.len()].copy_from_slice(part);
///     end += part.len();
/// });
/// assert_eq!(storage[..end], *b"\x02\0\0\0\0\0\0\0ab");
/// ```
#[inline]
pub fn frame_le_with(bytes: &[u8], append: &mut impl FnMut(&[u8])) {
    append(&prefix(bytes.len()));
    append(bytes);
}

/// [`frame_le_with`] for a destination that can refuse a part.
///
/// ```
/// use thin_rust_frame::try_frame_le_with;
///
/// // A budget of nine bytes admits the length and not the field behind it.
/// let mut budget = 9_usize;
/// let refused = try_frame_le_with(b"ab", |part| {
///     budget = budget.checked_sub(part.len()).ok_or("too long")?;
///     Ok(())
/// });
/// assert_eq!(refused, Err("too long"));
/// assert_eq!(budget, 1);
/// ```
///
/// # Errors
///
/// The first refusal of `append`. The parts before it stay where `append` put
/// them, and no part follows.
#[inline]
pub fn try_frame_le_with<E>(
    bytes: &[u8],
    mut append: impl FnMut(&[u8]) -> Result<(), E>,
) -> Result<(), E> {
    append(&prefix(bytes.len()))?;
    append(bytes)
}

/// Hands the little-endian frame of a text to `append` while the text is
/// rendered. No string is made of it: the length is written first, so the
/// caller states it as `length`, in bytes of UTF-8.
///
/// ```
/// use thin_rust_frame::frame_le_display_with;
///
/// let mut out = Vec::new();
/// frame_le_display_with(4, &1234, &mut |part| out.extend_from_slice(part))?;
/// assert_eq!(out, b"\x04\0\0\0\0\0\0\x001234");
/// # Ok::<(), core::fmt::Error>(())
/// ```
///
/// # Errors
///
/// When the text is not `length` bytes long, or its `Display` fails. `append`
/// has then taken the length and part of the text, so the caller discards what
/// it holds. It never takes more than `length` bytes of text.
///
/// `Display` has to pass on an error of its formatter, as [`core::fmt::Error`]
/// states. The refusal of a text that is too long relies on it.
pub fn frame_le_display_with(
    length: usize,
    value: &(impl fmt::Display + ?Sized),
    append: &mut impl FnMut(&[u8]),
) -> fmt::Result {
    struct Field<'a, F> {
        append: &'a mut F,
        remaining: usize,
    }

    impl<F: FnMut(&[u8])> fmt::Write for Field<'_, F> {
        fn write_str(&mut self, text: &str) -> fmt::Result {
            self.remaining = self.remaining.checked_sub(text.len()).ok_or(fmt::Error)?;
            (self.append)(text.as_bytes());
            Ok(())
        }
    }

    append(&prefix(length));
    let mut field = Field {
        append,
        remaining: length,
    };
    fmt::write(&mut field, format_args!("{value}"))?;
    if field.remaining == 0 {
        Ok(())
    } else {
        Err(fmt::Error)
    }
}

/// The length in bytes of the labelled frame of `label` and `value`, or `None`
/// where it exceeds `usize`.
///
/// ```
/// assert_eq!(thin_rust_frame::frame_be_labelled_len("k", b"vv"), Some(19));
/// ```
#[inline]
#[must_use]
pub const fn frame_be_labelled_len(label: &str, value: &[u8]) -> Option<usize> {
    match label.len().checked_add(value.len()) {
        Some(len) => len.checked_add(16),
        None => None,
    }
}

/// Appends the labelled frame of `label` and `value` to `out`: each as its
/// length in eight bytes, the most significant first, then its bytes.
///
/// Allocates at most once, and not where `out` has room for the frame.
///
/// ```
/// let mut out = Vec::new();
/// thin_rust_frame::frame_be_labelled(&mut out, "k", b"vv");
/// assert_eq!(out, b"\0\0\0\0\0\0\0\x01k\0\0\0\0\0\0\0\x02vv");
/// ```
///
/// # Panics
///
/// When the length of `out` would exceed `isize::MAX` bytes, as every growth
/// of a `Vec` does, and when the length of the frame exceeds `usize`.
#[cfg(feature = "std")]
#[inline]
#[expect(
    clippy::expect_used,
    reason = "no address space holds such a frame, and the growth of a Vec panics alike"
)]
pub fn frame_be_labelled(out: &mut Vec<u8>, label: &str, value: &[u8]) {
    out.reserve(frame_be_labelled_len(label, value).expect("the labelled frame exceeds usize"));
    frame_be_labelled_with(label, value, &mut |part| out.extend_from_slice(part));
}

/// Hands the labelled frame of `label` and `value` to `append` in four calls:
/// a length, the label, a length and the value. It allocates nothing.
///
/// ```
/// use thin_rust_frame::frame_be_labelled_with;
///
/// let mut parts = Vec::new();
/// frame_be_labelled_with("k", b"vv", &mut |part| parts.push(part.to_vec()));
/// assert_eq!(parts.concat(), b"\0\0\0\0\0\0\0\x01k\0\0\0\0\0\0\0\x02vv");
/// ```
#[inline]
pub fn frame_be_labelled_with(label: &str, value: &[u8], append: &mut impl FnMut(&[u8])) {
    append(&(label.len() as u64).to_be_bytes());
    append(label.as_bytes());
    append(&(value.len() as u64).to_be_bytes());
    append(value);
}

/// Compiles the examples of the README as documentation tests.
#[cfg(all(doctest, feature = "std"))]
#[doc = include_str!("../README.md")]
struct ReadmeExamples;
