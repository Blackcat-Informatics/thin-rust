// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Reading, writing and refusing allocate nothing.

#![forbid(unsafe_code)]

use std::hint::black_box;

use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow, Measurement};
use thin_rust_time::{DateTime, Instant, LeapSecond, Separator, parse_date_time};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

#[test]
fn a_round_trip_and_a_refusal_allocate_nothing() {
    let mut text = [0; Instant::MAX_TEXT_LEN];
    let read = |text| parse_date_time(black_box(text), Separator::Rfc3339, LeapSecond::MonthEnd);
    let window = CurrentThreadWindow::open();
    let written = read("1996-12-19T16:39:57.25-08:00")
        .and_then(DateTime::instant)
        .and_then(|instant| instant.format_to_slice(&mut text));
    let refused = read("2023-02-29T00:00:00Z");
    let measured = window.close();
    assert_eq!(measured, Measurement::default());
    assert_eq!(written, Ok(23));
    assert!(refused.is_err());
}
