// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Bounded reading and writing of Arrow IPC streams.
//!
//! [`StreamReader::new`] reads the schema of a stream and stops there, so a caller can
//! refuse a stream by its columns before any value is read.
//! [`StreamReader::next_batch`] then reads one record batch at a time. The arrays are
//! views that borrow from the input. [`read_schema`] reads a schema that is stored
//! alone, as in the metadata of a Parquet file.
//!
//! The caller sets every limit in [`Limits`] and states in [`Ending`] how the stream must
//! end. The reader follows the Arrow columnar format 1.5 and metadata versions V4 and V5.
//! It decodes every type but unions, run-end encoding, dictionaries and the view layouts.
//! The schema reports those too, and a batch that has one is refused. Compressed batches
//! and big-endian streams are refused as well.
//!
//! [`StreamWriter`] writes a stream into a vector of the caller, one batch at a time, from
//! iterators over the values of each column. It writes every type that the reader decodes,
//! under the limits in [`WriteLimits`]. The same values always give the same bytes.
//!
//! The crate contains no unsafe code. It builds for `wasm32-unknown-unknown`.

#![forbid(unsafe_code)]
#![no_std]
#![expect(
    clippy::map_err_ignore,
    reason = "a failed conversion holds nothing that the typed refusal lacks"
)]

extern crate alloc;

mod batch;
mod error;
mod flatbuffer;
mod limits;
mod output;
mod schema;
mod stream;
mod values;
mod write;

pub use batch::Batch;
pub use error::{ArrayFault, ArrowError};
pub use limits::{LimitKind, Limits, MAX_DEPTH, WriteLimits};
pub use schema::{
    DataType, DictionaryEncoding, Field, Fields, IntervalUnit, Metadata, Schema, TimeUnit,
};
pub use stream::{Ending, StreamReader, read_schema};
pub use values::{Array, Binary, Bits, Columns, DayTime, Fixed, Lists, MonthDayNano, Text, Values};
pub use write::{BatchWriter, FieldSpec, StreamWriter};

/// Compiles the examples of the README as documentation tests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeExamples;
