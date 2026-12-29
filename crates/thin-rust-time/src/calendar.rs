// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The proleptic Gregorian calendar over the years 0000 to 9999.

/// The number of days from 0000-01-01 to 1970-01-01.
const EPOCH: i64 = days_before_year(1970);

/// The days from 1970-01-01 to 0000-01-01 and to 9999-12-31.
const FIRST_DAY: i64 = -EPOCH;
const LAST_DAY: i64 = days_before_year(10_000) - 1 - EPOCH;

/// Whether `year` is a leap year of the Gregorian calendar.
#[must_use]
pub const fn is_leap_year(year: u16) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

/// The number of days in `month` of `year`. A month outside 1 to 12 has 31.
#[must_use]
pub const fn days_in_month(year: u16, month: u8) -> u8 {
    match month {
        2 if is_leap_year(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// A calendar date in the years 0000 to 9999.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date {
    year: u16,
    month: u8,
    day: u8,
}

impl Date {
    /// The date, or `None` when the year is above 9999, the month is outside
    /// 1 to 12 or the day is outside the month.
    #[must_use]
    pub fn new(year: u16, month: u8, day: u8) -> Option<Self> {
        if year > 9999 || !(1..=12).contains(&month) {
            return None;
        }
        if !(1..=days_in_month(year, month)).contains(&day) {
            return None;
        }
        Some(Self { year, month, day })
    }

    /// The year, from 0 to 9999.
    #[must_use]
    pub const fn year(self) -> u16 {
        self.year
    }

    /// The month, from 1 to 12.
    #[must_use]
    pub const fn month(self) -> u8 {
        self.month
    }

    /// The day of the month, from 1 to 31.
    #[must_use]
    pub const fn day(self) -> u8 {
        self.day
    }

    /// The number of days from 1970-01-01 to this date. It is negative
    /// before that day.
    #[must_use]
    pub fn days_since_epoch(self) -> i64 {
        let mut days = days_before_year(i64::from(self.year)) + i64::from(self.day) - 1;
        for month in 1..self.month {
            days += i64::from(days_in_month(self.year, month));
        }
        days - EPOCH
    }

    /// The date that lies `days` after 1970-01-01, or `None` when it falls
    /// outside the years 0000 to 9999.
    #[must_use]
    pub fn from_days(days: i64) -> Option<Self> {
        if !(FIRST_DAY..=LAST_DAY).contains(&days) {
            return None;
        }
        let days = days + EPOCH;
        // The mean year has 146,097 / 400 days. A year begins within two days
        // of its mean start, so the estimate is at most one year away.
        let mut year = days * 400 / 146_097;
        if days < days_before_year(year) {
            year -= 1;
        } else if days >= days_before_year(year + 1) {
            year += 1;
        }
        let mut rest = days - days_before_year(year);
        let year = u16::try_from(year).ok()?;
        let mut month = 1;
        while rest >= i64::from(days_in_month(year, month)) {
            rest -= i64::from(days_in_month(year, month));
            month += 1;
        }
        Self::new(year, month, u8::try_from(rest + 1).ok()?)
    }
}

/// The number of days from 0000-01-01 to the first day of `year`: 365 for
/// each year before it and one for each leap year among them. Year 0 is a
/// multiple of 4, of 100 and of 400, so each count of multiples rounds up.
const fn days_before_year(year: i64) -> i64 {
    365 * year + (year + 3) / 4 - (year + 99) / 100 + (year + 399) / 400
}
