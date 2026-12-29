// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The refusals of a read or a write.

use core::fmt::{self, Display, Formatter};

use thin_rust_error::StructuredError;

/// The field of a date or time that is outside its range.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Field {
    /// The month, from 1 to 12.
    Month,
    /// The day of the month, within the month.
    Day,
    /// The hour, from 0 to 23.
    Hour,
    /// The minute, from 0 to 59.
    Minute,
    /// The second, from 0 to 60, where 60 is a leap second.
    Second,
    /// The hour of an offset, from 0 to 23.
    OffsetHour,
    /// The minute of an offset, from 0 to 59.
    OffsetMinute,
}

impl Field {
    /// The name of the field, as structured inspection reports it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Month => "month",
            Self::Day => "day",
            Self::Hour => "hour",
            Self::Minute => "minute",
            Self::Second => "second",
            Self::OffsetHour => "offset-hour",
            Self::OffsetMinute => "offset-minute",
        }
    }
}

/// Why a date or time was refused, or a write did not fit.
///
/// Every offset counts bytes from the start of the text read.
///
/// Structured inspection reports `time-out-of-range` with `offset` and
/// `field`; `time-malformed`, `time-missing-offset`, `time-fraction-too-long`,
/// `time-separator-refused` and `time-leap-second-refused` with `offset`;
/// `time-output-too-short` with `needed` and `available`; and
/// `time-instant-out-of-range` and `time-nanos-out-of-range` with no field.
/// Making, copying and inspecting a refusal allocate nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum TimeError {
    /// The text does not have the shape of the grammar at `offset`.
    Malformed {
        /// The byte offset of the first byte that does not fit.
        offset: usize,
    },
    /// A field at `offset` lies outside its range.
    OutOfRange {
        /// The byte offset where the field begins.
        offset: usize,
        /// The field that lies outside its range.
        field: Field,
    },
    /// A date and time, or a time, ends without an offset.
    MissingOffset {
        /// The byte offset where the offset should begin.
        offset: usize,
    },
    /// The fraction of a second has more than nine digits.
    FractionTooLong {
        /// The byte offset of the tenth digit.
        offset: usize,
    },
    /// A space separates the date and time, and the caller admits only `T`.
    SeparatorRefused {
        /// The byte offset of the space.
        offset: usize,
    },
    /// A second of 60 is not a leap second under the caller's policy, or is
    /// not at 23:59 UTC.
    LeapSecondRefused {
        /// The byte offset of the seconds field.
        offset: usize,
    },
    /// The instant lies outside the years 0000 to 9999 in UTC.
    InstantOutOfRange,
    /// The nanoseconds are not below one billion.
    NanosOutOfRange,
    /// An output slice cannot hold the text.
    OutputTooShort {
        /// The number of bytes the text needs.
        needed: usize,
        /// The number of bytes the slice has.
        available: usize,
    },
}

impl TimeError {
    /// The byte offset of the fault in the text read, or `None` when the
    /// refusal concerns an instant or an output slice and no text.
    #[must_use]
    pub const fn offset(&self) -> Option<usize> {
        match *self {
            Self::Malformed { offset }
            | Self::OutOfRange { offset, .. }
            | Self::MissingOffset { offset }
            | Self::FractionTooLong { offset }
            | Self::SeparatorRefused { offset }
            | Self::LeapSecondRefused { offset } => Some(offset),
            Self::InstantOutOfRange | Self::NanosOutOfRange | Self::OutputTooShort { .. } => None,
        }
    }
}

impl Display for TimeError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match *self {
            Self::Malformed { offset } => write!(f, "date or time is malformed at byte {offset}"),
            Self::OutOfRange { offset, field } => {
                write!(f, "the {} at byte {offset} is out of range", field.name())
            }
            Self::MissingOffset { offset } => {
                write!(f, "date or time has no offset at byte {offset}")
            }
            Self::FractionTooLong { offset } => {
                write!(
                    f,
                    "the fraction of a second is longer than nine digits at byte {offset}"
                )
            }
            Self::SeparatorRefused { offset } => {
                write!(
                    f,
                    "a space at byte {offset} is not admitted between date and time"
                )
            }
            Self::LeapSecondRefused { offset } => {
                write!(
                    f,
                    "the second at byte {offset} is not an admitted leap second"
                )
            }
            Self::InstantOutOfRange => {
                f.write_str("the instant lies outside the years 0000 to 9999")
            }
            Self::NanosOutOfRange => f.write_str("nanoseconds must be below one billion"),
            Self::OutputTooShort { needed, available } => {
                write!(f, "a result of {needed} bytes does not fit in {available}")
            }
        }
    }
}

impl core::error::Error for TimeError {}

impl StructuredError for TimeError {
    thin_rust_error::error_visit! {
        Malformed { offset } => "time-malformed" {
            "offset" => ByteCount(*offset as u128),
        },
        OutOfRange { offset, field } => "time-out-of-range" {
            "offset" => ByteCount(*offset as u128),
            "field" => Code(field.name()),
        },
        MissingOffset { offset } => "time-missing-offset" {
            "offset" => ByteCount(*offset as u128),
        },
        FractionTooLong { offset } => "time-fraction-too-long" {
            "offset" => ByteCount(*offset as u128),
        },
        SeparatorRefused { offset } => "time-separator-refused" {
            "offset" => ByteCount(*offset as u128),
        },
        LeapSecondRefused { offset } => "time-leap-second-refused" {
            "offset" => ByteCount(*offset as u128),
        },
        InstantOutOfRange => "time-instant-out-of-range" {},
        NanosOutOfRange => "time-nanos-out-of-range" {},
        OutputTooShort { needed, available } => "time-output-too-short" {
            "needed" => ByteCount(*needed as u128),
            "available" => ByteCount(*available as u128),
        },
    }
}
