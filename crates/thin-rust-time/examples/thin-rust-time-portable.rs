// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Read a date and time with an offset, write its instant in UTC and observe
//! a refusal with its byte offset.

#![forbid(unsafe_code)]

use thin_rust_time::{DateTime, Field, Instant, LeapSecond, Separator, TimeError, parse_date_time};

fn main() {
    let read = |text| parse_date_time(text, Separator::WithSpace, LeapSecond::MonthEnd);

    let Ok(instant) = read("1996-12-19 16:39:57.50-08:00").and_then(DateTime::instant) else {
        unreachable!("the text is valid")
    };
    let mut out = [0; Instant::MAX_TEXT_LEN];
    assert_eq!(instant.format_to_slice(&mut out), Ok(22));
    assert_eq!(&out[..22], b"1996-12-20T00:39:57.5Z");

    let refusal = read("2023-02-29T00:00:00Z");
    let expected = TimeError::OutOfRange {
        offset: 8,
        field: Field::Day,
    };
    assert_eq!(refusal, Err(expected));
}
