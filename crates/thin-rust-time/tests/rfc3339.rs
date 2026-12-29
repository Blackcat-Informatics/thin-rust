// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Reading and writing against RFC 3339.

#![forbid(unsafe_code)]

use thin_rust_time::{
    DateTime, Field, Instant, LeapSecond, Separator, TimeError, parse_date, parse_date_time,
    parse_full_time,
};

fn read(text: &str) -> Result<DateTime, TimeError> {
    parse_date_time(text, Separator::Rfc3339, LeapSecond::AnyDay)
}

fn spell(instant: Instant) -> String {
    let mut out = [0; Instant::MAX_TEXT_LEN];
    let written = instant.format_to_slice(&mut out).unwrap_or(0);
    String::from_utf8_lossy(&out[..written]).into_owned()
}

/// The examples of RFC 3339, section 5.8. The seconds were computed with
/// Python's `datetime`, with a leap second read as the second before it.
#[test]
fn rfc_examples_name_the_right_instant() {
    for (text, seconds, nanos, utc) in [
        (
            "1985-04-12T23:20:50.52Z",
            482_196_050,
            520_000_000,
            "1985-04-12T23:20:50.52Z",
        ),
        (
            "1996-12-19T16:39:57-08:00",
            851_042_397,
            0,
            "1996-12-20T00:39:57Z",
        ),
        (
            "1990-12-31T23:59:60Z",
            662_687_999,
            0,
            "1990-12-31T23:59:59Z",
        ),
        (
            "1990-12-31T15:59:60-08:00",
            662_687_999,
            0,
            "1990-12-31T23:59:59Z",
        ),
        (
            "1937-01-01T12:00:27.87+00:20",
            -1_041_337_173,
            870_000_000,
            "1937-01-01T11:40:27.87Z",
        ),
    ] {
        let instant = read(text).and_then(DateTime::instant);
        assert_eq!(instant, Instant::new(seconds, nanos), "{text}");
        assert_eq!(instant.map(spell).as_deref(), Ok(utc), "{text}");
    }
}

#[test]
fn an_offset_moves_the_instant_across_day_month_and_year() {
    for (text, utc) in [
        ("2024-03-10T23:30:00-01:00", "2024-03-11T00:30:00Z"),
        ("2024-03-01T00:30:00+01:00", "2024-02-29T23:30:00Z"),
        ("2023-12-31T23:59:59-00:01", "2024-01-01T00:00:59Z"),
        ("2024-01-01T00:00:00+23:59", "2023-12-31T00:01:00Z"),
    ] {
        let instant = read(text).and_then(DateTime::instant);
        assert_eq!(instant.map(spell).as_deref(), Ok(utc), "{text}");
    }
}

#[test]
fn the_caller_chooses_the_leap_second_policy() {
    let policy =
        |text, leap| parse_date_time(text, Separator::Rfc3339, leap).map(|v| v.time().second());
    let refused = Err(TimeError::LeapSecondRefused { offset: 17 });
    for (text, any_day, month_end) in [
        ("1990-12-31T15:59:60-08:00", Ok(60), Ok(60)),
        ("1990-12-30T23:59:60Z", Ok(60), refused),
        // The offset moves the UTC day onto and off the end of a month.
        ("2017-01-01T00:59:60+01:00", Ok(60), Ok(60)),
        ("2016-12-31T00:59:60+01:00", Ok(60), refused),
        ("9999-12-31T23:59:60Z", Ok(60), Ok(60)),
        ("0000-01-01T00:59:60+01:00", Ok(60), Ok(60)),
        // Not 23:59 in UTC.
        ("1990-12-31T23:59:60-08:00", refused, refused),
        ("1990-12-31T12:00:60Z", refused, refused),
    ] {
        assert_eq!(policy(text, LeapSecond::AnyDay), any_day, "{text}");
        assert_eq!(policy(text, LeapSecond::MonthEnd), month_end, "{text}");
    }
    let alone = |leap| parse_full_time("23:59:60Z", leap).map(|v| v.time().second());
    assert_eq!(alone(LeapSecond::AnyDay), Ok(60));
    assert_eq!(
        alone(LeapSecond::MonthEnd),
        Err(TimeError::LeapSecondRefused { offset: 6 })
    );
}

#[test]
fn the_caller_chooses_the_separator() {
    let spaced = "2024-01-01 00:00:00Z";
    assert_eq!(
        read(spaced),
        Err(TimeError::SeparatorRefused { offset: 10 })
    );
    let admitted = parse_date_time(spaced, Separator::WithSpace, LeapSecond::AnyDay);
    assert_eq!(admitted, read("2024-01-01T00:00:00Z"));
    assert_eq!(admitted, read("2024-01-01t00:00:00z"));
    assert_eq!(
        parse_date_time(
            "2024-01-01_00:00:00Z",
            Separator::WithSpace,
            LeapSecond::AnyDay
        ),
        Err(TimeError::Malformed { offset: 10 })
    );
}

#[test]
fn a_date_alone_and_a_time_alone_are_read() {
    let date = parse_date("2000-02-29").map(|date| (date.year(), date.month(), date.day()));
    assert_eq!(date, Ok((2000, 2, 29)));
    assert_eq!(
        parse_date("2000-02-29T"),
        Err(TimeError::Malformed { offset: 10 })
    );

    assert_eq!(
        parse_full_time("07:32:00Z ", LeapSecond::AnyDay),
        Err(TimeError::Malformed { offset: 9 })
    );
    let time = parse_full_time("07:32:05.000000001-03:30", LeapSecond::AnyDay).map(|value| {
        let time = value.time();
        (
            time.hour(),
            time.minute(),
            time.second(),
            time.nanos(),
            value.offset().minutes(),
        )
    });
    assert_eq!(time, Ok((7, 32, 5, 1, -210)));
}

/// A local value has no instant, so its reader belongs to the adapter of the
/// format that has local values. This crate must not complete it.
#[test]
fn local_forms_and_omitted_seconds_are_refused() {
    assert_eq!(
        read("1979-05-27T07:32:00"),
        Err(TimeError::MissingOffset { offset: 19 })
    );
    assert_eq!(
        read("1979-05-27T07:32:00.5"),
        Err(TimeError::MissingOffset { offset: 21 })
    );
    assert_eq!(
        parse_full_time("07:32:00", LeapSecond::AnyDay),
        Err(TimeError::MissingOffset { offset: 8 })
    );
    assert_eq!(
        read("1979-05-27T07:32Z"),
        Err(TimeError::Malformed { offset: 16 })
    );
}

#[test]
fn an_unknown_local_offset_is_kept_apart_from_a_stated_one() {
    let unknown = |text| read(text).map(|v| (v.offset().minutes(), v.offset().is_local_unknown()));
    assert_eq!(unknown("2024-01-01T00:00:00-00:00"), Ok((0, true)));
    assert_eq!(unknown("2024-01-01T00:00:00+00:00"), Ok((0, false)));
    assert_eq!(unknown("2024-01-01T00:00:00Z"), Ok((0, true)));
}

#[test]
fn a_refusal_names_the_byte_of_the_fault() {
    let range = |offset, field| TimeError::OutOfRange { offset, field };
    let malformed = |offset| TimeError::Malformed { offset };
    for (text, error) in [
        ("", malformed(0)),
        ("+024-01-01T00:00:00Z", malformed(0)),
        ("2024-1-01T00:00:00Z", malformed(6)),
        ("2024-00-01T00:00:00Z", range(5, Field::Month)),
        ("2024-13-01T00:00:00Z", range(5, Field::Month)),
        ("2023-02-29T00:00:00Z", range(8, Field::Day)),
        ("2024-01-00T00:00:00Z", range(8, Field::Day)),
        ("2024-01-01T24:00:00Z", range(11, Field::Hour)),
        ("2024-01-01T00:60:00Z", range(14, Field::Minute)),
        ("2024-01-01T00:00:61Z", range(17, Field::Second)),
        ("2024-01-01T00:00:00.Z", malformed(20)),
        ("2024-01-01T00:00:00,5Z", malformed(19)),
        (
            "2024-01-01T00:00:00.1234567890Z",
            TimeError::FractionTooLong { offset: 29 },
        ),
        ("2024-01-01T00:00:00+24:00", range(20, Field::OffsetHour)),
        ("2024-01-01T00:00:00+00:60", range(23, Field::OffsetMinute)),
        ("2024-01-01T00:00:00+0000", malformed(22)),
        ("2024-01-01T00:00:00Zé", malformed(20)),
    ] {
        assert_eq!(read(text), Err(error), "{text}");
    }
}

#[test]
fn instants_and_the_writer_stop_at_the_years_0000_and_9999() {
    for (seconds, text) in [
        (-62_167_219_200, "0000-01-01T00:00:00Z"),
        (253_402_300_799, "9999-12-31T23:59:59Z"),
    ] {
        assert_eq!(Instant::new(seconds, 0).map(spell).as_deref(), Ok(text));
    }
    for seconds in [i64::MIN, -62_167_219_201, 253_402_300_800, i64::MAX] {
        assert_eq!(Instant::new(seconds, 0), Err(TimeError::InstantOutOfRange));
    }
    assert_eq!(
        Instant::new(0, 1_000_000_000),
        Err(TimeError::NanosOutOfRange)
    );
    for text in ["0000-01-01T00:00:00+00:01", "9999-12-31T23:59:59-00:01"] {
        assert_eq!(
            read(text).and_then(DateTime::instant),
            Err(TimeError::InstantOutOfRange)
        );
    }
}

#[test]
fn the_writer_drops_trailing_zeros_and_refuses_a_short_buffer_unwritten() {
    for (nanos, text) in [
        (0, "1970-01-01T00:00:00Z"),
        (100_000_000, "1970-01-01T00:00:00.1Z"),
        (120, "1970-01-01T00:00:00.00000012Z"),
        (999_999_999, "1970-01-01T00:00:00.999999999Z"),
    ] {
        assert_eq!(Instant::new(0, nanos).map(spell).as_deref(), Ok(text));
    }
    let mut short = [b'x'; 19];
    assert_eq!(
        Instant::new(0, 0).and_then(|instant| instant.format_to_slice(&mut short)),
        Err(TimeError::OutputTooShort {
            needed: 20,
            available: 19
        })
    );
    assert_eq!(short, [b'x'; 19]);
}
