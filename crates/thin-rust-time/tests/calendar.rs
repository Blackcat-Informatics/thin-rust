// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The calendar against a count of every day.

#![forbid(unsafe_code)]

use thin_rust_time::{Date, days_in_month, is_leap_year};

/// Counts each day of the years 0000 to 9999. The count is anchored at
/// 1970-01-01, and the lengths of the months are written out here.
#[test]
fn day_numbers_agree_with_a_count_of_every_day() {
    let mut days = -719_528;
    let mut epoch = None;
    for year in 0..=9999_u16 {
        let leap = if year % 100 == 0 {
            year % 400 == 0
        } else {
            year % 4 == 0
        };
        assert_eq!(is_leap_year(year), leap, "{year}");
        let february = if leap { 29 } else { 28 };
        let lengths = [31, february, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
        for (month, length) in (1_u8..).zip(lengths) {
            assert_eq!(days_in_month(year, month), length);
            for day in 1..=length {
                let date = Date::new(year, month, day);
                assert_eq!(date.map(Date::days_since_epoch), Some(days));
                assert_eq!(Date::from_days(days), date);
                if (year, month, day) == (1970, 1, 1) {
                    epoch = Some(days);
                }
                days += 1;
            }
            assert_eq!(Date::new(year, month, length + 1), None);
        }
    }
    assert_eq!(epoch, Some(0));
    for outside in [i64::MIN, -719_529, days, i64::MAX] {
        assert_eq!(Date::from_days(outside), None);
    }
}

#[test]
fn a_date_that_does_not_exist_is_refused() {
    assert!(Date::new(2000, 2, 29).is_some());
    for (year, month, day) in [
        (1900, 2, 29),
        (2023, 2, 29),
        (2024, 0, 1),
        (2024, 13, 1),
        (2024, 1, 0),
        (10_000, 1, 1),
    ] {
        assert_eq!(Date::new(year, month, day), None);
    }
}
