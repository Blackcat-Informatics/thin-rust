// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Length framing: fields of any length enter a hash preimage or a wire
//! encoding so that two different lists of fields never give the same bytes.
//!
//! | Operation | Items |
//! |---|---|
//! | frame a field into a buffer | `frame_le`, [`frame_le_into`] |
//! | frame a field into a digest or any other sink | [`frame_le_with`], [`try_frame_le_with`] |
//! | submit all pieces together | [`frame_le_parts`], [`frame_be_labelled_parts`] |
//! | frame text that is rendered on the way | [`frame_le_display_with`], [`frame_le_display_into`], `frame_le_display` |
//! | write the length alone | [`prefix`] |
//! | frame a label and a value with big-endian lengths | `frame_be_labelled`, [`frame_be_labelled_into`], [`frame_be_labelled_with`], [`try_frame_be_labelled_with`], [`frame_be_labelled_len`] |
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
//! `std` adds `frame_le`, `frame_le_display` and `frame_be_labelled`, which
//! append to a `Vec`, and the `AppendError` type. Every target runs the same
//! code, and no environment variable is read.

#![forbid(unsafe_code)]
#![no_std]

#[cfg(any(feature = "std", test))]
extern crate std;

mod domain;

#[cfg(feature = "std")]
use std::vec::Vec;

use core::fmt;

pub use domain::Domain;

/// A refusal when framing into a slice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum FrameError {
    /// The frame length in bytes exceeds `usize`.
    LengthOverflow,
    /// The destination slice is too short.
    OutputTooShort {
        /// Bytes required, including the prefix. For rendered text this
        /// counts through the first write that did not fit.
        needed: usize,
        /// Length of the destination slice in bytes.
        available: usize,
    },
    /// The value's [`fmt::Display`] implementation failed.
    Format,
}

impl fmt::Display for FrameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::LengthOverflow => f.write_str("frame length exceeds usize"),
            Self::OutputTooShort { needed, available } => {
                write!(f, "frame needs at least {needed} bytes, got {available}")
            }
            Self::Format => f.write_str("cannot format the field"),
        }
    }
}

impl core::error::Error for FrameError {}

impl From<fmt::Error> for FrameError {
    fn from(_: fmt::Error) -> Self {
        Self::Format
    }
}

/// A refusal when appending a formatted field to a vector.
#[cfg(feature = "std")]
#[derive(Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum AppendError {
    /// A vector could not grow to hold the next part.
    Reserve(std::collections::TryReserveError),
    /// The value's [`fmt::Display`] implementation failed.
    Format,
}

#[cfg(feature = "std")]
impl fmt::Display for AppendError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Reserve(error) => error.fmt(f),
            Self::Format => f.write_str("cannot format the field"),
        }
    }
}

#[cfg(feature = "std")]
impl core::error::Error for AppendError {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::Reserve(error) => Some(error),
            Self::Format => Some(&fmt::Error),
        }
    }
}

#[cfg(feature = "std")]
impl From<fmt::Error> for AppendError {
    fn from(_: fmt::Error) -> Self {
        Self::Format
    }
}

fn space(out: &mut [u8], needed: usize) -> Result<&mut [u8], FrameError> {
    let available = out.len();
    out.get_mut(..needed)
        .ok_or(FrameError::OutputTooShort { needed, available })
}

#[inline]
fn copy_parts<'a, const N: usize>(
    out: &'a mut [u8],
    parts: [&[u8]; N],
) -> Result<&'a mut [u8], FrameError> {
    let needed = parts
        .iter()
        .try_fold(0_usize, |len, part| len.checked_add(part.len()))
        .ok_or(FrameError::LengthOverflow)?;
    let frame = space(out, needed)?;
    let mut start = 0;
    for part in parts {
        let end = start + part.len();
        frame[start..end].copy_from_slice(part);
        start = end;
    }
    Ok(frame)
}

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

/// Number of bytes in a little-endian frame with a payload of `len` bytes.
/// Returns `None` if the prefix and payload together exceed `usize`.
#[must_use]
pub const fn frame_le_len(len: usize) -> Option<usize> {
    len.checked_add(8)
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

/// Writes the little-endian frame of `bytes` at the start of `out`.
/// Returns the written region. Leaves the rest untouched.
///
/// # Errors
///
/// Returns [`FrameError::OutputTooShort`] before writing anything when
/// the length and field do not fit.
#[inline]
pub fn frame_le_into<'a>(out: &'a mut [u8], bytes: &[u8]) -> Result<&'a mut [u8], FrameError> {
    frame_le_parts(bytes, |parts| copy_parts(out, parts))
}

/// Calls `send` once with the little-endian length and borrowed field, in
/// that order, and returns its result. The caller handles short writes.
///
/// # Panics
///
/// Only if `send` panics.
#[inline]
pub fn frame_le_parts<R>(bytes: &[u8], send: impl FnOnce([&[u8]; 2]) -> R) -> R {
    send([&prefix(bytes.len()), bytes])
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
    frame_le_parts(bytes, |parts| parts.into_iter().for_each(append));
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
    append: impl FnMut(&[u8]) -> Result<(), E>,
) -> Result<(), E> {
    frame_le_parts(bytes, |parts| parts.into_iter().try_for_each(append))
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
pub fn frame_le_display_with(
    length: usize,
    value: &(impl fmt::Display + ?Sized),
    append: &mut impl FnMut(&[u8]),
) -> fmt::Result {
    append(&prefix(length));
    let mut remaining = length;
    render(value, |bytes| {
        remaining = remaining.checked_sub(bytes.len()).ok_or(fmt::Error)?;
        append(bytes);
        Ok::<_, fmt::Error>(())
    })?;
    if remaining == 0 {
        Ok(())
    } else {
        Err(fmt::Error)
    }
}

/// Renders the field once into `out` after eight bytes for its length.
/// Writes the little-endian length on success and returns the entire frame.
/// The unused suffix stays untouched.
///
/// # Errors
///
/// Returns [`FrameError::OutputTooShort`] if a write does not fit,
/// [`FrameError::LengthOverflow`] if its end exceeds `usize`, and
/// [`FrameError::Format`] if the value fails to render. A slice shorter
/// than eight bytes is refused before rendering. On failure the prefix
/// stays unchanged, but bytes after it may hold part of the text.
///
/// # Panics
///
/// Only if the value's formatter panics.
pub fn frame_le_display_into<'a>(
    out: &'a mut [u8],
    value: &(impl fmt::Display + ?Sized),
) -> Result<&'a mut [u8], FrameError> {
    space(out, 8)?;
    let mut end = 8_usize;
    render(value, |bytes| {
        let next = end
            .checked_add(bytes.len())
            .ok_or(FrameError::LengthOverflow)?;
        space(out, next)?[end..].copy_from_slice(bytes);
        end = next;
        Ok::<_, FrameError>(())
    })?;
    out[..8].copy_from_slice(&prefix(end - 8));
    Ok(&mut out[..end])
}

/// Appends the little-endian frame of `value` in one formatting pass.
/// The vector can grow at each write. Reserve room first to avoid growth.
///
/// # Errors
///
/// Returns [`AppendError::Reserve`] if the vector cannot grow and
/// [`AppendError::Format`] if the value fails to render. In either case
/// the original length and contents are restored. Capacity can increase.
///
/// # Panics
///
/// Only if the value's formatter panics.
#[cfg(feature = "std")]
pub fn frame_le_display(
    out: &mut Vec<u8>,
    value: &(impl fmt::Display + ?Sized),
) -> Result<(), AppendError> {
    let start = out.len();
    out.try_reserve(8).map_err(AppendError::Reserve)?;
    out.extend_from_slice(&[0; 8]);
    let body = out.len();
    let result = render(value, |bytes| {
        out.try_reserve(bytes.len()).map_err(AppendError::Reserve)?;
        out.extend_from_slice(bytes);
        Ok(())
    });
    if result.is_err() {
        out.truncate(start);
    } else {
        let length = out.len() - body;
        out[start..body].copy_from_slice(&prefix(length));
    }
    result
}

/// Preserve the sink's first error through the formatter's unit error.
fn render<E: From<fmt::Error>>(
    value: &(impl fmt::Display + ?Sized),
    append: impl FnMut(&[u8]) -> Result<(), E>,
) -> Result<(), E> {
    struct Field<F, E> {
        append: F,
        failure: Option<E>,
    }

    impl<F: FnMut(&[u8]) -> Result<(), E>, E> fmt::Write for Field<F, E> {
        fn write_str(&mut self, text: &str) -> fmt::Result {
            if self.failure.is_some() {
                return Err(fmt::Error);
            }
            (self.append)(text.as_bytes()).map_err(|error| {
                self.failure = Some(error);
                fmt::Error
            })
        }
    }

    let mut field = Field {
        append,
        failure: None,
    };
    let result = fmt::write(&mut field, format_args!("{value}"));
    match field.failure {
        Some(error) => Err(error),
        None => result.map_err(E::from),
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

/// Writes the labelled frame at the start of `out`. Returns the written
/// region and leaves the rest untouched.
///
/// # Errors
///
/// Returns [`FrameError::LengthOverflow`] if the frame exceeds `usize`
/// and [`FrameError::OutputTooShort`] if it exceeds the slice. Neither
/// refusal changes `out`.
#[inline]
pub fn frame_be_labelled_into<'a>(
    out: &'a mut [u8],
    label: &str,
    value: &[u8],
) -> Result<&'a mut [u8], FrameError> {
    frame_be_labelled_parts(label, value, |parts| copy_parts(out, parts))
}

/// Calls `send` once with the label length, label bytes, value length and
/// value, in order. Both lengths are big-endian. The fields are borrowed.
/// Returns the result of `send`. The caller handles short writes.
///
/// # Panics
///
/// Only if `send` panics.
#[inline]
pub fn frame_be_labelled_parts<R>(
    label: &str,
    value: &[u8],
    send: impl FnOnce([&[u8]; 4]) -> R,
) -> R {
    send([
        &(label.len() as u64).to_be_bytes(),
        label.as_bytes(),
        &(value.len() as u64).to_be_bytes(),
        value,
    ])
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
    frame_be_labelled_parts(label, value, |parts| parts.into_iter().for_each(append));
}

/// [`frame_be_labelled_with`] for a destination that can refuse a part.
///
/// # Errors
///
/// Returns the first error from `append`. Earlier parts stay where the
/// sink put them and no later part is offered.
///
/// # Panics
///
/// Only if `append` panics.
#[inline]
pub fn try_frame_be_labelled_with<E>(
    label: &str,
    value: &[u8],
    append: impl FnMut(&[u8]) -> Result<(), E>,
) -> Result<(), E> {
    frame_be_labelled_parts(label, value, |parts| parts.into_iter().try_for_each(append))
}

/// Compiles the examples of the README as documentation tests.
#[cfg(all(doctest, feature = "std"))]
#[doc = include_str!("../README.md")]
struct ReadmeExamples;
