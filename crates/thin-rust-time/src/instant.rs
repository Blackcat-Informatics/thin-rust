// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Instants in UTC, and their one spelling.

use crate::{Date, DateTime, TimeError};

const DAY: i64 = 86_400;

/// 0000-01-01T00:00:00Z and 9999-12-31T23:59:59Z.
const FIRST_SECOND: i64 = -62_167_219_200;
const LAST_SECOND: i64 = 253_402_300_799;

/// An instant in the UTC years 0000 to 9999, as Unix time.
///
/// Unix time has no value for a leap second. A leap second takes the seconds
/// of the 23:59:59 before it and keeps its own fraction, so the two seconds
/// share their instants and the writer never spells `:60`. Read
/// [`DateTime::time`] where the difference matters.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Instant {
    seconds: i64,
    nanos: u32,
}

impl Instant {
    /// The length of the longest text that [`Instant::format_to_slice`] writes.
    pub const MAX_TEXT_LEN: usize = 30;

    /// The instant `nanos` nanoseconds after `seconds` seconds from
    /// 1970-01-01T00:00:00Z. The fraction runs forward for negative seconds
    /// too.
    ///
    /// # Errors
    ///
    /// [`TimeError::NanosOutOfRange`] for one billion nanoseconds or more, and
    /// [`TimeError::InstantOutOfRange`] outside the years 0000 to 9999.
    pub fn new(seconds: i64, nanos: u32) -> Result<Self, TimeError> {
        if nanos >= 1_000_000_000 {
            return Err(TimeError::NanosOutOfRange);
        }
        if !(FIRST_SECOND..=LAST_SECOND).contains(&seconds) {
            return Err(TimeError::InstantOutOfRange);
        }
        Ok(Self { seconds, nanos })
    }

    /// The whole seconds from 1970-01-01T00:00:00Z, negative before it.
    #[must_use]
    pub const fn seconds(self) -> i64 {
        self.seconds
    }

    /// The nanoseconds after [`Instant::seconds`], below one billion.
    #[must_use]
    pub const fn nanos(self) -> u32 {
        self.nanos
    }

    /// Writes `YYYY-MM-DDTHH:MM:SS[.fraction]Z` to the start of `out` and
    /// returns its length. The fraction is absent when it is zero and has no
    /// trailing zeros, so equal instants have equal texts.
    ///
    /// # Errors
    ///
    /// [`TimeError::OutputTooShort`], with nothing written. A buffer of
    /// [`Instant::MAX_TEXT_LEN`] bytes holds every text.
    pub fn format_to_slice(self, out: &mut [u8]) -> Result<usize, TimeError> {
        let date =
            Date::from_days(self.seconds.div_euclid(DAY)).ok_or(TimeError::InstantOutOfRange)?;
        let second_of_day = self.seconds.rem_euclid(DAY).unsigned_abs();

        let mut text = *b"0000-00-00T00:00:00.000000000Z";
        write_digits(&mut text[..4], u64::from(date.year()));
        write_digits(&mut text[5..7], u64::from(date.month()));
        write_digits(&mut text[8..10], u64::from(date.day()));
        write_digits(&mut text[11..13], second_of_day / 3600);
        write_digits(&mut text[14..16], second_of_day / 60 % 60);
        write_digits(&mut text[17..19], second_of_day % 60);
        write_digits(&mut text[20..29], u64::from(self.nanos));

        let mut end = 19;
        if self.nanos != 0 {
            end = 29;
            while text[end - 1] == b'0' {
                end -= 1;
            }
        }
        text[end] = b'Z';
        let needed = end + 1;
        let available = out.len();
        out.get_mut(..needed)
            .ok_or(TimeError::OutputTooShort { needed, available })?
            .copy_from_slice(&text[..needed]);
        Ok(needed)
    }
}

impl DateTime {
    /// The instant that this date and time names, with the offset applied.
    /// [`Instant`] states how a leap second maps.
    ///
    /// # Errors
    ///
    /// [`TimeError::InstantOutOfRange`] when the offset moves the instant
    /// outside the UTC years 0000 to 9999.
    pub fn instant(self) -> Result<Instant, TimeError> {
        let time = self.time();
        let minutes = i64::from(time.hour()) * 60 + i64::from(time.minute())
            - i64::from(self.offset().minutes());
        let seconds =
            self.date().days_since_epoch() * DAY + minutes * 60 + i64::from(time.second().min(59));
        Instant::new(seconds, time.nanos())
    }
}

/// Fills `field` with the decimal digits of `value`, with leading zeros.
fn write_digits(field: &mut [u8], mut value: u64) {
    for byte in field.iter_mut().rev() {
        // One decimal digit always fits.
        *byte = b'0' + (value % 10) as u8;
        value /= 10;
    }
}
