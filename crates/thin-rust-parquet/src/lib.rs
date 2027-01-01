// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Bounded reading and writing of Parquet files.
//!
//! [`ParquetFile::open`] reads the footer of a file: its schema, its row groups and its
//! metadata. It reads no page, so a caller can refuse a file by its columns before any
//! value is read. [`ParquetFile::column`] then reads one column of one row group as a
//! stream of values, nulls and ends of lists. It decodes data pages of versions 1 and 2
//! with plain values, and levels and booleans in runs. Byte strings and text borrow from
//! the input. Compressed pages, dictionary pages, other encodings and encrypted files are
//! refused. Page checksums are not verified.
//!
//! [`ParquetWriter`] writes a file from the same values, nulls and ends of lists. It appends
//! one row group at a time to a vector of the caller, in data pages of version 1 with plain
//! values, and restores the vector where it refuses one.
//!
//! The caller sets every limit in [`Limits`] and [`WriteLimits`]. The crate follows the
//! Parquet format 2.10.0 and the compact protocol of Apache Thrift.
//!
//! The crate contains no unsafe code. It builds for `wasm32-unknown-unknown`.

#![forbid(unsafe_code)]
#![no_std]
#![expect(
    clippy::map_err_ignore,
    reason = "a failed conversion holds nothing that the typed refusal lacks"
)]

extern crate alloc;

mod column;
mod encode;
mod error;
mod file;
mod hybrid;
mod limits;
mod page;
mod schema;
mod thrift;
mod write;

pub use column::{ColumnReader, Event};
pub use error::ParquetError;
pub use file::ParquetFile;
pub use limits::{LimitKind, Limits, MAX_DEPTH};
pub use schema::{DataType, Field, Fields, Logical, Physical, TimeUnit};
pub use write::{FieldSpec, ParquetWriter, RowGroupWriter, TypeSpec, WriteLimits};

/// Compiles the examples of the README as documentation tests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeExamples;
