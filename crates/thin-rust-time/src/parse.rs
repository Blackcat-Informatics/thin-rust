// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Readers for the grammar of RFC 3339, section 5.6.

use crate::{Date, Field, TimeError};

/// What may stand between a date and a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Separator {
    /// `T` or `t`, as the grammar of RFC 3339 has it.
    Rfc3339,
    /// `T`, `t` or one space, which RFC 3339 lets an application choose for
    /// readability.
    WithSpace,
}

/// Where a second of 60 is admitted. Under both policies it must fall at
/// 23:59:60 in UTC, after the offset is applied.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LeapSecond {
    /// On any day.
    AnyDay,
    /// Only on the last day of a month in UTC. A time that is read without a
    /// date cannot show its day, so a second of 60 in it is refused.
    MonthEnd,
}

/// A time of day, from 00:00:00 to 23:59:60.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TimeOfDay {
    hour: u8,
    minute: u8,
    second: u8,
    nanos: u32,
}

impl TimeOfDay {
    /// The hour, from 0 to 23.
    #[must_use]
    pub const fn hour(self) -> u8 {
        self.hour
    }

    /// The minute, from 0 to 59.
    #[must_use]
    pub const fn minute(self) -> u8 {
        self.minute
    }

    /// The second, from 0 to 60, where 60 is a leap second.
    #[must_use]
    pub const fn second(self) -> u8 {
        self.second
    }

    /// The fraction of the second in nanoseconds, below one billion.
    #[must_use]
    pub const fn nanos(self) -> u32 {
        self.nanos
    }
}

/// The offset of a local time from UTC.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Offset {
    minutes: i16,
    local_unknown: bool,
}

impl Offset {
    /// Local time minus UTC in minutes, from -1439 to 1439.
    #[must_use]
    pub const fn minutes(self) -> i16 {
        self.minutes
    }

    /// Whether the text wrote `Z` or `-00:00`, by which the time in UTC is
    /// known and the local offset is not. `+00:00` states that UTC is the
    /// local reference. RFC 9557, section 2.2, gives `Z` this meaning in its
    /// revision of RFC 3339, section 4.3.
    #[must_use]
    pub const fn is_local_unknown(self) -> bool {
        self.local_unknown
    }
}

/// A time of day with its offset, the `full-time` of RFC 3339.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FullTime {
    time: TimeOfDay,
    offset: Offset,
}

impl FullTime {
    /// The local time of day.
    #[must_use]
    pub const fn time(self) -> TimeOfDay {
        self.time
    }

    /// The offset of the local time from UTC.
    #[must_use]
    pub const fn offset(self) -> Offset {
        self.offset
    }
}

/// A date and a time of day with an offset, as the text wrote them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DateTime {
    date: Date,
    full_time: FullTime,
}

impl DateTime {
    /// The local date.
    #[must_use]
    pub const fn date(self) -> Date {
        self.date
    }

    /// The local time of day.
    #[must_use]
    pub const fn time(self) -> TimeOfDay {
        self.full_time.time
    }

    /// The offset of the local date and time from UTC.
    #[must_use]
    pub const fn offset(self) -> Offset {
        self.full_time.offset
    }
}

/// Reads a date alone, `YYYY-MM-DD`.
///
/// # Errors
///
/// [`TimeError::Malformed`] where the text leaves the grammar, and
/// [`TimeError::OutOfRange`] for a month or a day that does not exist.
pub fn parse_date(text: &str) -> Result<Date, TimeError> {
    let mut cursor = Cursor::new(text);
    let date = cursor.date()?;
    cursor.end()?;
    Ok(date)
}

/// Reads a time with its offset and no date, such as `23:20:50.52Z`.
///
/// # Errors
///
/// The refusals of [`parse_date_time`] that concern the time.
pub fn parse_full_time(text: &str, leap: LeapSecond) -> Result<FullTime, TimeError> {
    let mut cursor = Cursor::new(text);
    let full_time = cursor.full_time(None, leap)?;
    cursor.end()?;
    Ok(full_time)
}

/// Reads a date and a time with its offset, such as
/// `1996-12-19T16:39:57-08:00`. `T` and `Z` may be in lower case.
///
/// # Errors
///
/// The first refusal from left to right, at its byte offset:
///
/// - [`TimeError::Malformed`] where the text leaves the grammar;
/// - [`TimeError::OutOfRange`] for a field outside its range;
/// - [`TimeError::SeparatorRefused`] for a space under [`Separator::Rfc3339`];
/// - [`TimeError::FractionTooLong`] for more than nine digits of fraction;
/// - [`TimeError::MissingOffset`] when the text ends after the time.
///
/// A second of 60 that `leap` does not admit is
/// [`TimeError::LeapSecondRefused`], once the offset has been read.
pub fn parse_date_time(
    text: &str,
    separator: Separator,
    leap: LeapSecond,
) -> Result<DateTime, TimeError> {
    let mut cursor = Cursor::new(text);
    let date = cursor.date()?;
    match (cursor.peek(), separator) {
        (Some(b'T' | b't'), _) | (Some(b' '), Separator::WithSpace) => cursor.at += 1,
        (Some(b' '), Separator::Rfc3339) => {
            return Err(TimeError::SeparatorRefused { offset: cursor.at });
        }
        _ => return Err(cursor.malformed()),
    }
    let full_time = cursor.full_time(Some(date), leap)?;
    cursor.end()?;
    Ok(DateTime { date, full_time })
}

/// A position in the text being read.
struct Cursor<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Cursor<'a> {
    const fn new(text: &'a str) -> Self {
        Self {
            bytes: text.as_bytes(),
            at: 0,
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.at).copied()
    }

    const fn malformed(&self) -> TimeError {
        TimeError::Malformed { offset: self.at }
    }

    fn digit(&mut self) -> Result<u8, TimeError> {
        let byte = self.peek().filter(u8::is_ascii_digit);
        let byte = byte.ok_or_else(|| self.malformed())?;
        self.at += 1;
        Ok(byte - b'0')
    }

    fn literal(&mut self, expected: u8) -> Result<(), TimeError> {
        if self.peek() != Some(expected) {
            return Err(self.malformed());
        }
        self.at += 1;
        Ok(())
    }

    fn end(&self) -> Result<(), TimeError> {
        if self.at == self.bytes.len() {
            Ok(())
        } else {
            Err(self.malformed())
        }
    }

    /// Two digits, at most `last`.
    fn pair(&mut self, field: Field, last: u8) -> Result<u8, TimeError> {
        let offset = self.at;
        let value = self.digit()? * 10 + self.digit()?;
        if value > last {
            return Err(TimeError::OutOfRange { offset, field });
        }
        Ok(value)
    }

    fn date(&mut self) -> Result<Date, TimeError> {
        let mut year = 0;
        for _ in 0..4 {
            year = year * 10 + u16::from(self.digit()?);
        }
        self.literal(b'-')?;
        let month_at = self.at;
        let month = self.pair(Field::Month, 12)?;
        if month == 0 {
            return Err(TimeError::OutOfRange {
                offset: month_at,
                field: Field::Month,
            });
        }
        self.literal(b'-')?;
        let offset = self.at;
        let day = self.pair(Field::Day, 31)?;
        Date::new(year, month, day).ok_or(TimeError::OutOfRange {
            offset,
            field: Field::Day,
        })
    }

    fn full_time(&mut self, date: Option<Date>, leap: LeapSecond) -> Result<FullTime, TimeError> {
        let hour = self.pair(Field::Hour, 23)?;
        self.literal(b':')?;
        let minute = self.pair(Field::Minute, 59)?;
        self.literal(b':')?;
        let second_at = self.at;
        let second = self.pair(Field::Second, 60)?;
        let nanos = self.fraction()?;
        let offset = self.offset()?;
        let time = TimeOfDay {
            hour,
            minute,
            second,
            nanos,
        };
        if second == 60 && !admits_leap_second(date, time, offset, leap) {
            return Err(TimeError::LeapSecondRefused { offset: second_at });
        }
        Ok(FullTime { time, offset })
    }

    fn fraction(&mut self) -> Result<u32, TimeError> {
        if self.peek() != Some(b'.') {
            return Ok(0);
        }
        self.at += 1;
        let mut nanos = u32::from(self.digit()?) * 100_000_000;
        let mut unit = 10_000_000;
        while let Some(byte @ b'0'..=b'9') = self.peek() {
            if unit == 0 {
                return Err(TimeError::FractionTooLong { offset: self.at });
            }
            nanos += u32::from(byte - b'0') * unit;
            unit /= 10;
            self.at += 1;
        }
        Ok(nanos)
    }

    fn offset(&mut self) -> Result<Offset, TimeError> {
        let sign = match self.peek() {
            Some(b'Z' | b'z') => {
                self.at += 1;
                return Ok(Offset {
                    minutes: 0,
                    local_unknown: true,
                });
            }
            Some(b'+') => 1,
            Some(b'-') => -1,
            Some(_) => return Err(self.malformed()),
            None => return Err(TimeError::MissingOffset { offset: self.at }),
        };
        self.at += 1;
        let hours = self.pair(Field::OffsetHour, 23)?;
        self.literal(b':')?;
        let minutes = i16::from(hours) * 60 + i16::from(self.pair(Field::OffsetMinute, 59)?);
        Ok(Offset {
            minutes: sign * minutes,
            local_unknown: sign < 0 && minutes == 0,
        })
    }
}

/// Whether `time`, whose second is 60, is a leap second that `leap` admits.
fn admits_leap_second(
    date: Option<Date>,
    time: TimeOfDay,
    offset: Offset,
    leap: LeapSecond,
) -> bool {
    let utc_minute = i64::from(time.hour) * 60 + i64::from(time.minute) - i64::from(offset.minutes);
    if utc_minute.rem_euclid(1440) != 1439 {
        return false;
    }
    match (leap, date) {
        (LeapSecond::AnyDay, _) => true,
        (LeapSecond::MonthEnd, None) => false,
        (LeapSecond::MonthEnd, Some(date)) => {
            let next_day = date.days_since_epoch() + utc_minute.div_euclid(1440) + 1;
            // The one day after 9999-12-31 also begins a month.
            Date::from_days(next_day).is_none_or(|next| next.day() == 1)
        }
    }
}
