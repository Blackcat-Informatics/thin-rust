// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The refusals of the reader and the writer.

use core::fmt;

use thin_rust_allocation::StorageError;
use thin_rust_error::{StructuredError, error_visit};

use crate::limits::{LimitKind, wide};

/// Why a stream is refused, when it is read or when it is written.
///
/// An `offset` is a position in the stream: in the input of the reader, or in what the
/// writer has written. A `field` is the position of a field in the
/// schema, where each field is counted before its children.
///
/// Structured inspection reports the codes `arrow-limit`, `arrow-storage`,
/// `arrow-truncated`, `arrow-missing-end`, `arrow-trailing`, `arrow-file-format`,
/// `arrow-missing-continuation`, `arrow-misaligned`, `arrow-malformed-metadata`,
/// `arrow-invalid-text`, `arrow-unexpected-message`, `arrow-unsupported-version`,
/// `arrow-unsupported-byte-order`, `arrow-unsupported-feature`,
/// `arrow-unsupported-compression`, `arrow-unknown-type`, `arrow-invalid-type`,
/// `arrow-unsupported-type`, `arrow-unsupported-dictionary`, `arrow-array-count`,
/// `arrow-buffer-count`, `arrow-invalid-array`, `arrow-wrong-values`, `arrow-slot-count`,
/// `arrow-null-slot`, `arrow-value-length`, `arrow-offset-range`, `arrow-missing-array`
/// and `arrow-extra-array`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ArrowError {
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
    /// The input ends inside a message.
    Truncated {
        /// The start of the part that is not complete.
        offset: usize,
    },
    /// The input ends without the end-of-stream marker that the caller requires.
    MissingEnd {
        /// The length of the input.
        offset: usize,
    },
    /// Bytes follow the end of the stream or of the schema message.
    Trailing {
        /// The first of these bytes.
        offset: usize,
    },
    /// The input is in the Arrow file format, which this reader does not take.
    FileFormat,
    /// A message does not start with the continuation indicator. Writers before version
    /// 0.15.0 of Arrow leave it out.
    MissingContinuation {
        /// The start of the message.
        offset: usize,
    },
    /// The size of a message part, or the position of a buffer, is not a multiple of 8.
    Misaligned {
        /// The position of the message or of its buffer descriptions.
        offset: usize,
    },
    /// An offset, a length or a value of the message metadata is not valid.
    MalformedMetadata {
        /// The position of the metadata that is not valid.
        offset: usize,
    },
    /// Text is not UTF-8.
    InvalidText {
        /// The position of the table or of the column value that has the text.
        offset: usize,
    },
    /// A message is not of the kind that its place in the stream requires.
    UnexpectedMessage {
        /// The start of the message.
        offset: usize,
        /// The number of its kind in the union `MessageHeader`.
        kind: u8,
    },
    /// The metadata version is not V4 or V5.
    UnsupportedVersion {
        /// The start of the message.
        offset: usize,
        /// The number of the version in the enumeration `MetadataVersion`.
        version: i16,
    },
    /// The values are big-endian.
    UnsupportedByteOrder {
        /// The position of the schema.
        offset: usize,
    },
    /// The schema names a feature that this reader does not know.
    UnsupportedFeature {
        /// The position of the schema.
        offset: usize,
        /// The number of the feature.
        feature: i64,
    },
    /// The buffers of a batch are compressed.
    UnsupportedCompression {
        /// The position of the batch description.
        offset: usize,
        /// The number of the codec in the enumeration `CompressionType`.
        codec: u8,
    },
    /// A field has a type that the format does not define.
    UnknownType {
        /// The field.
        field: usize,
        /// The number of the type in the union `Type`.
        kind: u8,
    },
    /// A field has a type whose parameters or children the format does not allow.
    InvalidType {
        /// The field.
        field: usize,
    },
    /// A batch has a column of a type that the schema can state and that this crate does
    /// not decode, or a schema to write has a field of such a type.
    UnsupportedType {
        /// The first field with such a type.
        field: usize,
    },
    /// A batch has a dictionary-encoded column, which this reader does not decode.
    UnsupportedDictionary {
        /// The first dictionary-encoded field.
        field: usize,
    },
    /// A batch does not describe one array for each field.
    ArrayCount {
        /// The position of the descriptions.
        offset: usize,
        /// The number of fields.
        expected: usize,
        /// The number of descriptions.
        found: usize,
    },
    /// A batch does not describe the buffers that its types require.
    BufferCount {
        /// The position of the descriptions.
        offset: usize,
        /// The number that the types require.
        expected: usize,
        /// The number of descriptions.
        found: usize,
    },
    /// An array of a batch is not valid for its type.
    InvalidArray {
        /// The field of the array.
        field: usize,
        /// The part that is not valid.
        fault: ArrayFault,
        /// The position of the description of the part.
        offset: usize,
    },
    /// The values given for a field are not of the form that its type stores.
    WrongValues {
        /// The field.
        field: usize,
    },
    /// The values given for a field are fewer or more than its slots.
    SlotCount {
        /// The field.
        field: usize,
        /// The number of slots.
        expected: usize,
    },
    /// A null is given for a field that cannot be null.
    NullSlot {
        /// The field.
        field: usize,
        /// The slot in its array.
        slot: usize,
    },
    /// A byte string or a list does not have the length that the type states.
    ValueLength {
        /// The field.
        field: usize,
        /// The slot in its array.
        slot: usize,
        /// The length of the type.
        expected: usize,
        /// The length that was given.
        found: usize,
    },
    /// The total length of the values or lists passes what the offsets of the type or the
    /// address space hold.
    OffsetRange {
        /// The field.
        field: usize,
        /// The slot in its array, or zero for lists of one length.
        slot: usize,
    },
    /// A batch to write ends before every field has its array.
    MissingArray {
        /// The first field without an array.
        field: usize,
    },
    /// An array is given after every field has one.
    ExtraArray {
        /// The number of fields.
        fields: usize,
    },
}

/// The part of an array that is not valid.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ArrayFault {
    /// The length is negative, too large for the target, or not the length that the
    /// parent requires.
    Length,
    /// The null count is negative, is not the number of zeros in the validity bitmap, or is
    /// not the length of an array of the null type.
    NullCount,
    /// The range of a buffer is not inside the body of the message.
    BufferRange,
    /// A buffer is shorter than its array requires.
    BufferLength,
    /// The offsets are negative, decrease, or lead beyond the values.
    Offsets,
}

impl ArrayFault {
    /// The stable name of the fault, which structured inspection reports.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Length => "length",
            Self::NullCount => "null-count",
            Self::BufferRange => "buffer-range",
            Self::BufferLength => "buffer-length",
            Self::Offsets => "offsets",
        }
    }
}

impl fmt::Display for ArrayFault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl fmt::Display for ArrowError {
    #[expect(clippy::too_many_lines, reason = "one arm for each refusal")]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::Limit {
                kind,
                limit,
                offset,
            } => write!(f, "byte {offset} exceeds the {kind} limit of {limit}"),
            Self::Storage { error } => write!(f, "a reservation failed: {error}"),
            Self::Truncated { offset } => write!(f, "the input ends in the part at byte {offset}"),
            Self::MissingEnd { offset } => {
                write!(f, "the input ends at byte {offset} without the end marker")
            }
            Self::Trailing { offset } => write!(f, "unexpected bytes from byte {offset}"),
            Self::FileFormat => f.write_str("the input is an Arrow file, not an Arrow stream"),
            Self::MissingContinuation { offset } => write!(
                f,
                "the message at byte {offset} has no continuation indicator"
            ),
            Self::Misaligned { offset } => {
                write!(
                    f,
                    "a size or position at byte {offset} is not a multiple of 8"
                )
            }
            Self::MalformedMetadata { offset } => {
                write!(f, "the metadata at byte {offset} is not valid")
            }
            Self::InvalidText { offset } => write!(f, "the text at byte {offset} is not UTF-8"),
            Self::UnexpectedMessage { offset, kind } => {
                write!(
                    f,
                    "a message of kind {kind} at byte {offset} is out of place"
                )
            }
            Self::UnsupportedVersion { offset, version } => write!(
                f,
                "the message at byte {offset} has metadata version {version}, not V4 or V5"
            ),
            Self::UnsupportedByteOrder { offset } => {
                write!(f, "the schema at byte {offset} states big-endian values")
            }
            Self::UnsupportedFeature { offset, feature } => {
                write!(f, "the schema at byte {offset} needs feature {feature}")
            }
            Self::UnsupportedCompression { offset, codec } => {
                write!(
                    f,
                    "the batch at byte {offset} is compressed by codec {codec}"
                )
            }
            Self::UnknownType { field, kind } => {
                write!(f, "field {field} has the unknown type {kind}")
            }
            Self::InvalidType { field } => write!(f, "the type of field {field} is not valid"),
            Self::UnsupportedType { field } => {
                write!(f, "the type of field {field} is not decoded")
            }
            Self::UnsupportedDictionary { field } => {
                write!(f, "the dictionary of field {field} is not decoded")
            }
            Self::ArrayCount {
                offset,
                expected,
                found,
            } => write_counts(f, offset, "arrays", expected, found),
            Self::BufferCount {
                offset,
                expected,
                found,
            } => write_counts(f, offset, "buffers", expected, found),
            Self::InvalidArray {
                field,
                fault,
                offset,
            } => write!(
                f,
                "the array of field {field}, described at byte {offset}, is not valid: {fault}"
            ),
            Self::WrongValues { field } => {
                write!(
                    f,
                    "the values for field {field} do not have the form of its type"
                )
            }
            Self::SlotCount { field, expected } => {
                write!(
                    f,
                    "field {field} does not get one value for each of {expected} slots"
                )
            }
            Self::NullSlot { field, slot } => {
                write!(
                    f,
                    "slot {slot} of field {field} is null, which the field does not allow"
                )
            }
            Self::ValueLength {
                field,
                slot,
                expected,
                found,
            } => write!(
                f,
                "slot {slot} of field {field} has the length {found}, expected {expected}"
            ),
            Self::OffsetRange { field, slot } => write!(
                f,
                "the total length of field {field} is too large at slot {slot}"
            ),
            Self::MissingArray { field } => write!(f, "the batch has no array for field {field}"),
            Self::ExtraArray { fields } => {
                write!(f, "the batch has more arrays than its {fields} fields")
            }
        }
    }
}

fn write_counts(
    f: &mut fmt::Formatter<'_>,
    offset: usize,
    parts: &str,
    expected: usize,
    found: usize,
) -> fmt::Result {
    write!(
        f,
        "the batch at byte {offset} describes {found} {parts}, expected {expected}"
    )
}

impl core::error::Error for ArrowError {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::Storage { error } => Some(error),
            _ => None,
        }
    }
}

/// The codes start with `arrow-`. Every position, count and limit is an unsigned number.
impl StructuredError for ArrowError {
    error_visit! {
        Limit { kind, limit, offset } => "arrow-limit" {
            "kind" => Text(kind.name()),
            "limit" => Unsigned(u128::from(*limit)),
            "offset" => Unsigned(u128::from(wide(*offset))),
        },
        Storage { error } => "arrow-storage" {
            "cause" => Cause(error),
        },
        Truncated { offset } => "arrow-truncated" {
            "offset" => Unsigned(u128::from(wide(*offset))),
        },
        MissingEnd { offset } => "arrow-missing-end" {
            "offset" => Unsigned(u128::from(wide(*offset))),
        },
        Trailing { offset } => "arrow-trailing" {
            "offset" => Unsigned(u128::from(wide(*offset))),
        },
        FileFormat => "arrow-file-format" {},
        MissingContinuation { offset } => "arrow-missing-continuation" {
            "offset" => Unsigned(u128::from(wide(*offset))),
        },
        Misaligned { offset } => "arrow-misaligned" {
            "offset" => Unsigned(u128::from(wide(*offset))),
        },
        MalformedMetadata { offset } => "arrow-malformed-metadata" {
            "offset" => Unsigned(u128::from(wide(*offset))),
        },
        InvalidText { offset } => "arrow-invalid-text" {
            "offset" => Unsigned(u128::from(wide(*offset))),
        },
        UnexpectedMessage { offset, kind } => "arrow-unexpected-message" {
            "offset" => Unsigned(u128::from(wide(*offset))),
            "kind" => Unsigned(u128::from(*kind)),
        },
        UnsupportedVersion { offset, version } => "arrow-unsupported-version" {
            "offset" => Unsigned(u128::from(wide(*offset))),
            "version" => Signed(i128::from(*version)),
        },
        UnsupportedByteOrder { offset } => "arrow-unsupported-byte-order" {
            "offset" => Unsigned(u128::from(wide(*offset))),
        },
        UnsupportedFeature { offset, feature } => "arrow-unsupported-feature" {
            "offset" => Unsigned(u128::from(wide(*offset))),
            "feature" => Signed(i128::from(*feature)),
        },
        UnsupportedCompression { offset, codec } => "arrow-unsupported-compression" {
            "offset" => Unsigned(u128::from(wide(*offset))),
            "codec" => Unsigned(u128::from(*codec)),
        },
        UnknownType { field, kind } => "arrow-unknown-type" {
            "field" => Unsigned(u128::from(wide(*field))),
            "kind" => Unsigned(u128::from(*kind)),
        },
        InvalidType { field } => "arrow-invalid-type" {
            "field" => Unsigned(u128::from(wide(*field))),
        },
        UnsupportedType { field } => "arrow-unsupported-type" {
            "field" => Unsigned(u128::from(wide(*field))),
        },
        UnsupportedDictionary { field } => "arrow-unsupported-dictionary" {
            "field" => Unsigned(u128::from(wide(*field))),
        },
        ArrayCount { offset, expected, found } => "arrow-array-count" {
            "offset" => Unsigned(u128::from(wide(*offset))),
            "expected" => Unsigned(u128::from(wide(*expected))),
            "found" => Unsigned(u128::from(wide(*found))),
        },
        BufferCount { offset, expected, found } => "arrow-buffer-count" {
            "offset" => Unsigned(u128::from(wide(*offset))),
            "expected" => Unsigned(u128::from(wide(*expected))),
            "found" => Unsigned(u128::from(wide(*found))),
        },
        InvalidArray { field, fault, offset } => "arrow-invalid-array" {
            "field" => Unsigned(u128::from(wide(*field))),
            "fault" => Text(fault.name()),
            "offset" => Unsigned(u128::from(wide(*offset))),
        },
        WrongValues { field } => "arrow-wrong-values" {
            "field" => Unsigned(u128::from(wide(*field))),
        },
        SlotCount { field, expected } => "arrow-slot-count" {
            "field" => Unsigned(u128::from(wide(*field))),
            "expected" => Unsigned(u128::from(wide(*expected))),
        },
        NullSlot { field, slot } => "arrow-null-slot" {
            "field" => Unsigned(u128::from(wide(*field))),
            "slot" => Unsigned(u128::from(wide(*slot))),
        },
        ValueLength { field, slot, expected, found } => "arrow-value-length" {
            "field" => Unsigned(u128::from(wide(*field))),
            "slot" => Unsigned(u128::from(wide(*slot))),
            "expected" => Unsigned(u128::from(wide(*expected))),
            "found" => Unsigned(u128::from(wide(*found))),
        },
        OffsetRange { field, slot } => "arrow-offset-range" {
            "field" => Unsigned(u128::from(wide(*field))),
            "slot" => Unsigned(u128::from(wide(*slot))),
        },
        MissingArray { field } => "arrow-missing-array" {
            "field" => Unsigned(u128::from(wide(*field))),
        },
        ExtraArray { fields } => "arrow-extra-array" {
            "fields" => Unsigned(u128::from(wide(*fields))),
        },
    }
}
