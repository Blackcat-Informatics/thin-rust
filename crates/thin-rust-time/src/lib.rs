// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! RFC 3339 date and time, with the calendar arithmetic that it needs.
//!
//! A reader takes a date, a full time (a time with its offset) or a date and
//! time, under a [`Separator`] and a [`LeapSecond`] policy chosen by the
//! caller. A writer gives the one UTC spelling of an [`Instant`]. The crate
//! reads no clock, no time zone database and no locale.
//!
//! ```
//! use thin_rust_time::{Instant, LeapSecond, Separator, parse_date_time};
//!
//! let parsed = parse_date_time("1985-04-12T23:20:50.52Z", Separator::Rfc3339, LeapSecond::AnyDay);
//! let instant = parsed.and_then(|value| value.instant()).expect("RFC 3339 section 5.8");
//! assert_eq!((instant.seconds(), instant.nanos()), (482_196_050, 520_000_000));
//!
//! let mut out = [0; Instant::MAX_TEXT_LEN];
//! let written = instant.format_to_slice(&mut out).expect("the buffer holds the text");
//! assert_eq!(&out[..written], b"1985-04-12T23:20:50.52Z");
//! ```
//!
//! A date-time without an offset is refused. Its local value has no instant,
//! so a caller that reads a local form must complete it itself and must not
//! present a completed offset as one the text asserted. The
//! [time contract](https://github.com/Blackcat-Informatics/thin-rust/blob/main/docs/contracts/time.md)
//! states the division.
//!
//! The crate links `core` only and allocates nothing. No operation runs in
//! constant time by contract.

#![forbid(unsafe_code)]
#![no_std]

mod calendar;
mod error;
mod instant;
mod parse;

pub use calendar::{Date, days_in_month, is_leap_year};
pub use error::{Field, TimeError};
pub use instant::Instant;
pub use parse::{
    DateTime, FullTime, LeapSecond, Offset, Separator, TimeOfDay, parse_date, parse_date_time,
    parse_full_time,
};

/// Compiles the examples of the README as documentation tests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeExamples;
