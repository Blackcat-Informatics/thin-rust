// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Measure reading a timestamp, writing an instant and the calendar.

#![forbid(unsafe_code)]

use std::error::Error;
use std::hint::black_box;
use std::io::{self, Write as _};
use std::time::Instant as Clock;

use thin_rust_time::{Date, DateTime, Instant, LeapSecond, Separator, parse_date_time};

/// Calls in each of the 11 batches of one operation.
const CALLS: u32 = 200_000;

#[expect(
    clippy::disallowed_methods,
    reason = "the table is this benchmark's result on standard output"
)]
fn main() -> Result<(), Box<dyn Error>> {
    let text = "1996-12-19T16:39:57.123456789-08:00";
    let instant = Instant::new(851_042_397, 123_456_789)?;
    let mut spelled = [0; Instant::MAX_TEXT_LEN];

    let read = |text| {
        parse_date_time(text, Separator::Rfc3339, LeapSecond::MonthEnd).and_then(DateTime::instant)
    };
    let days_and_back = |day| Date::from_days(day).map(Date::days_since_epoch);
    assert_eq!(read(text), Ok(instant));
    assert_eq!(instant.format_to_slice(&mut spelled), Ok(30));
    assert_eq!(&spelled, b"1996-12-20T00:39:57.123456789Z");
    assert!((0..i64::from(CALLS)).all(|day| days_and_back(day) == Some(day)));

    let mut batches = [[0.0; 11]; 3];
    // The first round warms up and is not recorded.
    for round in 0..=11 {
        let start = Clock::now();
        for _ in 0..CALLS {
            black_box(read(black_box(text))).ok();
        }
        let after_read = Clock::now();
        for _ in 0..CALLS {
            black_box(black_box(instant).format_to_slice(black_box(&mut spelled))).ok();
        }
        let after_write = Clock::now();
        for day in 0..CALLS {
            black_box(days_and_back(black_box(i64::from(day))));
        }
        let ends = [
            after_read - start,
            after_write - after_read,
            after_write.elapsed(),
        ];
        if round == 0 {
            continue;
        }
        for (times, elapsed) in batches.iter_mut().zip(ends) {
            times[round - 1] = elapsed.as_secs_f64() * 1e9 / f64::from(CALLS);
        }
    }

    let mut out = io::stdout().lock();
    writeln!(
        out,
        "operation calls median_ns min_ns max_ns, then each batch in ascending order"
    )?;
    for (name, times) in ["read-to-instant", "write-instant", "day-round-trip"]
        .iter()
        .zip(&mut batches)
    {
        times.sort_by(f64::total_cmp);
        write!(
            out,
            "{name} {CALLS} {:.2} {:.2} {:.2}",
            times[5], times[0], times[10]
        )?;
        for time in times {
            write!(out, " {time:.2}")?;
        }
        writeln!(out)?;
    }
    Ok(())
}
