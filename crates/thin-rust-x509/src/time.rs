// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The validity period of a certificate, as UTC times.

use crate::der::{Cursor, Element, GENERALIZED_TIME, UTC_TIME};
use crate::error::CertificateError;

/// A point in time in UTC, to the second.
///
/// RFC 5280 gives a `UTCTime`, which has two digits of year, for the years 1950 to 2049,
/// and a `GeneralizedTime`, which has four, for the years from 2050. The reader takes the
/// first form for the first range only, and refuses a `GeneralizedTime` before 2050.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Time {
    year: u16,
    month: u8,
    day: u8,
    hour: u8,
    minute: u8,
    second: u8,
}

impl Time {
    /// The year, as four digits.
    #[must_use]
    pub const fn year(&self) -> u16 {
        self.year
    }

    /// The month, from 1 to 12.
    #[must_use]
    pub const fn month(&self) -> u8 {
        self.month
    }

    /// The day of the month, from 1 to the last day of the month.
    #[must_use]
    pub const fn day(&self) -> u8 {
        self.day
    }

    /// The hour, from 0 to 23.
    #[must_use]
    pub const fn hour(&self) -> u8 {
        self.hour
    }

    /// The minute, from 0 to 59.
    #[must_use]
    pub const fn minute(&self) -> u8 {
        self.minute
    }

    /// The second, from 0 to 59. A leap second is not in the form that RFC 5280 gives.
    #[must_use]
    pub const fn second(&self) -> u8 {
        self.second
    }
}

/// The period in which a certificate is valid, from `not_before` to `not_after`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Validity {
    not_before: Time,
    not_after: Time,
}

impl Validity {
    /// The first instant of the period.
    #[must_use]
    pub const fn not_before(&self) -> Time {
        self.not_before
    }

    /// The last instant of the period.
    #[must_use]
    pub const fn not_after(&self) -> Time {
        self.not_after
    }

    /// Reads the SEQUENCE of two times in `element`.
    pub(crate) fn read(element: Element<'_>) -> Result<Self, CertificateError> {
        let mut children: Cursor<'_> = element.children();
        let not_before = time(children.next()?)?;
        let not_after = time(children.next()?)?;
        children.finish()?;
        Ok(Self {
            not_before,
            not_after,
        })
    }
}

/// Reads a `UTCTime` or a `GeneralizedTime` in the form `YYMMDDHHMMSSZ` or
/// `YYYYMMDDHHMMSSZ`.
fn time(element: Element<'_>) -> Result<Time, CertificateError> {
    let invalid = CertificateError::InvalidTime {
        offset: element.content_offset,
    };
    let content = element.content;
    let (year, digits) = match element.tag {
        UTC_TIME => {
            let digits = content.get(..12).ok_or(invalid)?;
            if content.len() != 13 {
                return Err(invalid);
            }
            let two = u16::from(two_digits(digits.get(0..2), invalid)?);
            // RFC 5280: years from 50 to 99 are in the 1900s, and the others in the 2000s.
            let year = if two >= 50 { 1900 + two } else { 2000 + two };
            (year, digits.get(2..).ok_or(invalid)?)
        }
        GENERALIZED_TIME => {
            if content.len() != 15 {
                return Err(invalid);
            }
            let high = u16::from(two_digits(content.get(0..2), invalid)?);
            let low = u16::from(two_digits(content.get(2..4), invalid)?);
            let year = high * 100 + low;
            if year < 2050 {
                return Err(invalid);
            }
            (year, content.get(4..14).ok_or(invalid)?)
        }
        _ => {
            return Err(CertificateError::UnexpectedTag {
                offset: element.offset,
                expected: UTC_TIME,
                found: element.tag,
            });
        }
    };
    if content.last() != Some(&b'Z') {
        return Err(invalid);
    }
    let month = two_digits(digits.get(0..2), invalid)?;
    let day = two_digits(digits.get(2..4), invalid)?;
    let hour = two_digits(digits.get(4..6), invalid)?;
    let minute = two_digits(digits.get(6..8), invalid)?;
    let second = two_digits(digits.get(8..10), invalid)?;
    if !(1..=12).contains(&month)
        || day < 1
        || day > days_in_month(year, month)
        || hour > 23
        || minute > 59
        || second > 59
    {
        return Err(invalid);
    }
    Ok(Time {
        year,
        month,
        day,
        hour,
        minute,
        second,
    })
}

/// Two decimal digits, as a number from 0 to 99.
fn two_digits(pair: Option<&[u8]>, invalid: CertificateError) -> Result<u8, CertificateError> {
    match pair {
        Some([tens @ b'0'..=b'9', units @ b'0'..=b'9']) => Ok((tens - b'0') * 10 + (units - b'0')),
        _ => Err(invalid),
    }
}

/// The days of a month in a year of the Gregorian calendar.
const fn days_in_month(year: u16, month: u8) -> u8 {
    match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}
