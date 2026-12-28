// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! DEFLATE (RFC 1951) and gzip (RFC 1952), at once and in a stream.
//!
//! | Operation | Items |
//! |---|---|
//! | compress a slice | [`gzip::compress`], [`deflate::compress`] |
//! | compress in parts | [`Deflater`], `GzipWriter` |
//! | reuse an encoder | [`Deflater::restart`], [`gzip::append_member`] |
//! | reserve before encoding | [`Deflater::try_new`], [`gzip::try_reserve`], [`deflate::try_reserve`] |
//! | decompress a slice | [`gzip::decompress_with_limit`], [`inflate::decompress_with_limit`], [`inflate::decompress_into`] |
//! | decompress in parts | [`GzipDecoder`], [`Inflater`], `GzipReader` |
//! | decide about each gzip member | [`GzipDecoder::feed_member`], [`MemberHeader`] |
//! | length of a common prefix | [`common_prefix_len`] |
//!
//! ```
//! use thin_rust_deflate::{ErrorKind, Level, gzip};
//!
//! let record = b"the same words, the same words, the same words".as_slice();
//! let packed = gzip::compress(record, Level::DEFAULT);
//! assert!(packed.len() < record.len());
//! assert_eq!(gzip::decompress_with_limit(&packed, 46).as_deref(), Ok(record));
//!
//! let refused = gzip::decompress_with_limit(&packed, 45).map_err(|error| error.kind());
//! assert_eq!(refused, Err(ErrorKind::LimitExceeded { limit: 45 }));
//! ```
//!
//! The crate reads and writes raw DEFLATE streams and the gzip container. It
//! does not provide the zlib container of RFC 1950, which has another header
//! and an Adler-32 checksum.
//!
//! # Decoding
//!
//! The decoders are push-based: they take input in chunks of any size, never
//! block, and report how much input they took and how much output they gave.
//! One core serves a reader, a call for a whole slice and a stream callback in
//! WebAssembly. Every gzip member is decoded and checked, its CRC-32 and its
//! length modulo 2^32. Bytes after the last member that do not begin another
//! one are refused. [`GzipDecoder::feed_member`] stops after the header of each
//! member and after its trailer, so that the caller decides whether to go on.
//!
//! A refusal is an [`Error`] with its [`ErrorKind`] and the offset in the
//! input. A limit on the decoded bytes refuses the first byte past it. Set one
//! for input that you do not trust: a stream can expand to about a thousand
//! times its size. Blocks without output cost time in proportion to the length
//! of the input, which the caller bounds. The optional fields of a gzip header
//! are skipped and never stored, and each has a limit of its own, which a new
//! decoder leaves open.
//!
//! # Encoding
//!
//! The output depends only on the input bytes, the level and the places of
//! explicit flushes. It is the same on every processor and target, however the
//! input is split over calls. The gzip header carries no time, no name and no
//! operating system (`MTIME` 0, `XFL` 0, `OS` 255). A later minor version may
//! choose other blocks and matches, so compare decoded bytes across versions
//! and not compressed ones. The bytes are not those of any other encoder.
//!
//! # The `std` feature
//!
//! The crate links `core` and `alloc`. The default feature `std` adds
//! `GzipReader` and `GzipWriter` over [`std::io`](https://doc.rust-lang.org/std/io/)
//! and the conversion of an [`Error`] into `std::io::Error`. It changes no
//! other item and no result. No environment variable is read.
//!
//! # Cost
//!
//! A decoder allocates its window of 128 KiB when it is made and its code
//! tables with the first block that needs them. It keeps both for later
//! blocks and members, and [`Inflater::max_live_heap_bytes`] bounds them.
//! [`Deflater::max_live_heap_bytes`] bounds the encoder at each level.
//! A whole slice at level zero allocates only its result. For streaming
//! output the caller supplies a buffer and can drain it after each call.

#![forbid(unsafe_code)]
#![no_std]

extern crate alloc;
#[cfg(any(feature = "std", test))]
extern crate std;

#[expect(
    clippy::inline_always,
    reason = "a call for each match costs more than the copy"
)]
mod copy;
#[expect(
    clippy::cast_possible_truncation,
    reason = "each value is bounded by the field, table or window it indexes"
)]
#[expect(
    clippy::inline_always,
    reason = "a call for each token slows the encoder down"
)]
pub mod deflate;
mod error;
#[expect(
    clippy::cast_possible_truncation,
    reason = "a size is stored modulo 2^32, and a part is no longer than the whole"
)]
pub mod gzip;
#[expect(
    clippy::cast_possible_truncation,
    reason = "symbols, code lengths and table offsets have at most sixteen bits"
)]
mod huffman;
#[expect(
    clippy::cast_possible_truncation,
    reason = "a mask keeps each value within the width of its field"
)]
pub mod inflate;
mod prefix;
#[cfg(feature = "std")]
#[expect(
    clippy::cast_possible_truncation,
    reason = "RFC 1952 stores a size modulo 2^32"
)]
mod stream;
#[expect(
    clippy::cast_possible_truncation,
    reason = "the tables hold values of at most sixteen bits"
)]
mod tables;

pub use deflate::{Deflater, Level, UnfinishedStream};
pub use error::{Alphabet, Error, ErrorKind};
pub use gzip::{GzipDecoder, MemberHeader, MemberProgress, MemberStatus};
pub use inflate::{FeedError, Inflater, Progress, Status};
pub use prefix::common_prefix_len;
#[cfg(feature = "std")]
pub use stream::{GzipReader, GzipWriter};

/// Compiles the examples of the README as documentation tests.
#[cfg(all(doctest, feature = "std"))]
#[doc = include_str!("../README.md")]
struct ReadmeExamples;
