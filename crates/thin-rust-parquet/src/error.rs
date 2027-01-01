// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The refusals of the reader and the writer.

use core::fmt;

use thin_rust_allocation::StorageError;
use thin_rust_error::{StructuredError, error_sources, error_visit};

use crate::limits::{LimitKind, wide};

/// Why a file or a write is refused.
///
/// An `offset` is a position in the file. Where a file is read, a `field` is the position of
/// an element in the schema of the file: the root is 0 and each element is counted before
/// its children. Where a file is written, it is the position of a
/// [`FieldSpec`](crate::FieldSpec): the first field of the schema is 0 and each field is
/// counted before those below it.
///
/// Structured inspection reports the codes `parquet-limit`, `parquet-storage`,
/// `parquet-not-parquet`, `parquet-truncated`, `parquet-encrypted`,
/// `parquet-malformed-metadata`, `parquet-invalid-text`, `parquet-unknown-type`,
/// `parquet-invalid-type`, `parquet-wrong-name`, `parquet-external-data`,
/// `parquet-invalid-arrow-schema`, `parquet-wrong-value`, `parquet-wrong-rows`,
/// `parquet-inconsistent-column`, `parquet-missing-column`, `parquet-no-column`,
/// `parquet-unsupported-compression`, `parquet-unsupported-encoding`,
/// `parquet-unsupported-page` and `parquet-invalid-page`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ParquetError {
    /// The next step would exceed a limit of the caller.
    Limit {
        /// The limit.
        kind: LimitKind,
        /// Its value.
        limit: u64,
        /// The position of the part that exceeds it.
        offset: usize,
    },
    /// The allocator refused a reservation that the limits allow.
    Storage {
        /// The refusal.
        error: StorageError,
    },
    /// The input does not start and end with the magic number of a Parquet file.
    NotParquet {
        /// The position where the magic number is expected.
        offset: usize,
    },
    /// The input is too short for the parts that it states.
    Truncated {
        /// The position of the part that does not fit.
        offset: usize,
    },
    /// The footer or a column is encrypted.
    Encrypted {
        /// The position that states the encryption.
        offset: usize,
    },
    /// A metadata structure is not valid.
    MalformedMetadata {
        /// The position of the part that is not valid.
        offset: usize,
    },
    /// Text is not UTF-8.
    InvalidText {
        /// The position of the text.
        offset: usize,
    },
    /// The schema has a physical type, a logical type or a time unit that this crate does
    /// not know.
    UnknownType {
        /// The element of the schema.
        field: usize,
    },
    /// A field to write has another name than the format fixes for it.
    WrongName {
        /// The field of the schema.
        field: usize,
        /// The name that the format fixes.
        name: &'static str,
    },
    /// An element of the schema has annotations, parameters or children that the format
    /// does not allow together.
    InvalidType {
        /// The element of the schema.
        field: usize,
    },
    /// A column chunk keeps its data in another file.
    ExternalData {
        /// The position of the column chunk.
        offset: usize,
    },
    /// The Arrow schema in the metadata is not Base64.
    InvalidArrowSchema {
        /// The position of the byte of the encoded text that is refused.
        offset: usize,
    },
    /// A part of a column to write does not fit its field.
    WrongValue {
        /// The position of the column.
        column: usize,
        /// The position of the part among those of the column.
        event: usize,
    },
    /// A column to write has another number of rows than its row group.
    WrongRows {
        /// The position of the column.
        column: usize,
        /// The rows that it has.
        rows: u64,
    },
    /// A column to write states other lengths or nulls of a list or a group than the
    /// column before it.
    InconsistentColumn {
        /// The position of the column.
        column: usize,
    },
    /// A row group to write ends before a column.
    MissingColumn {
        /// The position of the column.
        column: usize,
    },
    /// The file has no such row group or column.
    NoColumn {
        /// The row group.
        group: usize,
        /// The column.
        column: usize,
    },
    /// A column states a compression codec.
    UnsupportedCompression {
        /// The column.
        column: usize,
        /// The number of the codec in the enumeration `CompressionCodec`.
        codec: i32,
    },
    /// A page codes its values or levels in a way that this crate does not decode.
    UnsupportedEncoding {
        /// The column.
        column: usize,
        /// The number in the enumeration `Encoding`.
        encoding: i32,
    },
    /// A page is not a data page. A dictionary page has the kind 2.
    UnsupportedPage {
        /// The position of the page header.
        offset: usize,
        /// The number in the enumeration `PageType`.
        kind: i32,
    },
    /// A page does not hold what its header, its column and its row group state.
    InvalidPage {
        /// The position of the page, or of the end of the pages.
        offset: usize,
    },
}

impl fmt::Display for ParquetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::Limit {
                kind,
                limit,
                offset,
            } => write!(f, "byte {offset} exceeds the {kind} limit of {limit}"),
            Self::Storage { error } => write!(f, "a reservation failed: {error}"),
            Self::NotParquet { offset } => {
                write!(f, "byte {offset} does not start the magic number PAR1")
            }
            Self::Truncated { offset } => write!(f, "the input ends in the part at byte {offset}"),
            Self::Encrypted { offset } => {
                write!(
                    f,
                    "byte {offset} states an encrypted file, which is not read"
                )
            }
            Self::MalformedMetadata { offset } => {
                write!(f, "the metadata at byte {offset} is not valid")
            }
            Self::InvalidText { offset } => write!(f, "the text at byte {offset} is not UTF-8"),
            Self::UnknownType { field } => {
                write!(f, "element {field} of the schema has an unknown type")
            }
            Self::InvalidType { field } => {
                write!(f, "the type of element {field} of the schema is not valid")
            }
            Self::WrongName { field, name } => {
                write!(f, "field {field} of the schema has to have the name {name}")
            }
            Self::ExternalData { offset } => write!(
                f,
                "the column chunk at byte {offset} keeps its data in another file"
            ),
            Self::InvalidArrowSchema { offset } => {
                write!(
                    f,
                    "the Arrow schema is not Base64 at byte {offset} of its text"
                )
            }
            Self::WrongValue { column, event } => {
                write!(f, "part {event} of column {column} does not fit its field")
            }
            Self::WrongRows { column, rows } => {
                write!(
                    f,
                    "column {column} has {rows} rows, which is not what its row group has"
                )
            }
            Self::InconsistentColumn { column } => {
                write!(f, "column {column} disagrees with the column before it")
            }
            Self::MissingColumn { column } => write!(f, "column {column} is not written"),
            Self::NoColumn { group, column } => {
                write!(f, "the file has no column {column} in row group {group}")
            }
            Self::UnsupportedCompression { column, codec } => {
                write!(f, "column {column} states the compression codec {codec}")
            }
            Self::UnsupportedEncoding { column, encoding } => {
                write!(
                    f,
                    "column {column} has the encoding {encoding}, which is not decoded"
                )
            }
            Self::UnsupportedPage { offset, kind } => write!(
                f,
                "the page at byte {offset} has the kind {kind}, not a data page"
            ),
            Self::InvalidPage { offset } => write!(f, "the page at byte {offset} is not valid"),
        }
    }
}

error_sources!(ParquetError, patterns Self::Storage { error } => error);

/// The codes start with `parquet-`. Every position, count and limit is an unsigned number.
impl StructuredError for ParquetError {
    error_visit! {
        Limit { kind, limit, offset } => "parquet-limit" {
            "kind" => Text(kind.name()),
            "limit" => Unsigned(u128::from(*limit)),
            "offset" => Unsigned(u128::from(wide(*offset))),
        },
        Storage { error } => "parquet-storage" {
            "cause" => Cause(error),
        },
        NotParquet { offset } => "parquet-not-parquet" {
            "offset" => Unsigned(u128::from(wide(*offset))),
        },
        Truncated { offset } => "parquet-truncated" {
            "offset" => Unsigned(u128::from(wide(*offset))),
        },
        Encrypted { offset } => "parquet-encrypted" {
            "offset" => Unsigned(u128::from(wide(*offset))),
        },
        MalformedMetadata { offset } => "parquet-malformed-metadata" {
            "offset" => Unsigned(u128::from(wide(*offset))),
        },
        InvalidText { offset } => "parquet-invalid-text" {
            "offset" => Unsigned(u128::from(wide(*offset))),
        },
        UnknownType { field } => "parquet-unknown-type" {
            "field" => Unsigned(u128::from(wide(*field))),
        },
        InvalidType { field } => "parquet-invalid-type" {
            "field" => Unsigned(u128::from(wide(*field))),
        },
        WrongName { field, name } => "parquet-wrong-name" {
            "field" => Unsigned(u128::from(wide(*field))),
            "name" => Text(name),
        },
        ExternalData { offset } => "parquet-external-data" {
            "offset" => Unsigned(u128::from(wide(*offset))),
        },
        InvalidArrowSchema { offset } => "parquet-invalid-arrow-schema" {
            "offset" => Unsigned(u128::from(wide(*offset))),
        },
        WrongValue { column, event } => "parquet-wrong-value" {
            "column" => Unsigned(u128::from(wide(*column))),
            "event" => Unsigned(u128::from(wide(*event))),
        },
        WrongRows { column, rows } => "parquet-wrong-rows" {
            "column" => Unsigned(u128::from(wide(*column))),
            "rows" => Unsigned(u128::from(*rows)),
        },
        InconsistentColumn { column } => "parquet-inconsistent-column" {
            "column" => Unsigned(u128::from(wide(*column))),
        },
        MissingColumn { column } => "parquet-missing-column" {
            "column" => Unsigned(u128::from(wide(*column))),
        },
        NoColumn { group, column } => "parquet-no-column" {
            "group" => Unsigned(u128::from(wide(*group))),
            "column" => Unsigned(u128::from(wide(*column))),
        },
        UnsupportedCompression { column, codec } => "parquet-unsupported-compression" {
            "column" => Unsigned(u128::from(wide(*column))),
            "codec" => Signed(i128::from(*codec)),
        },
        UnsupportedEncoding { column, encoding } => "parquet-unsupported-encoding" {
            "column" => Unsigned(u128::from(wide(*column))),
            "encoding" => Signed(i128::from(*encoding)),
        },
        UnsupportedPage { offset, kind } => "parquet-unsupported-page" {
            "offset" => Unsigned(u128::from(wide(*offset))),
            "kind" => Signed(i128::from(*kind)),
        },
        InvalidPage { offset } => "parquet-invalid-page" {
            "offset" => Unsigned(u128::from(wide(*offset))),
        },
    }
}
