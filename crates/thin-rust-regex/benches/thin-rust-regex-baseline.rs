// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Time the public operations on one pattern for each way of a search.
//!
//! Each benchmark is named `regex/<operation>/<way>`. A literal and anchored runs
//! need no program, `one-pass` writes its groups in one walk, `bits` holds its
//! states in one word for a Boolean search, and `ordered` takes the general
//! machine. The text has 4,096 bytes and its match at the end. Each answer is
//! checked before it is timed. A line gives the median time of a call and the
//! median absolute deviation across 25 batches. An argument selects the
//! benchmarks whose name contains it.

#![forbid(unsafe_code)]
#![expect(
    clippy::expect_used,
    reason = "a benchmark stops when one of its fixed patterns is refused"
)]

use std::hint::black_box;
use std::io::{self, Write as _};
use std::time::{Duration, Instant};

use thin_rust_regex::{CaptureLocations, Match, MatchLimits, Regex};

const BYTES: usize = 4096;
const BATCHES: usize = 25;
/// The least time of a batch, far above the resolution of the clock.
const BATCH: Duration = Duration::from_millis(8);

/// Times one routine for each name that the filters of the command line admit.
struct Bench {
    filters: Vec<String>,
    way: &'static str,
}

impl Bench {
    #[expect(
        clippy::disallowed_methods,
        reason = "the table is this benchmark's result on standard output"
    )]
    fn time<R>(&self, operation: &str, mut routine: impl FnMut() -> R) {
        let name = format!("regex/{operation}/{}", self.way);
        if !self.filters.is_empty() && !self.filters.iter().any(|part| name.contains(part)) {
            return;
        }
        let mut batch = |calls: u32| {
            let start = Instant::now();
            for _ in 0..calls {
                black_box(routine());
            }
            start.elapsed()
        };
        let mut calls = 1;
        while batch(calls) < BATCH {
            calls *= 2;
        }
        let mut times = [(); BATCHES].map(|()| batch(calls).as_secs_f64() * 1e9 / f64::from(calls));
        let middle = median(&mut times);
        let deviation = median(&mut times.map(|time| (time - middle).abs()));
        writeln!(
            io::stdout(),
            "{name}: {middle:.1} ns ± {deviation:.1}, {calls} calls in a batch"
        )
        .expect("the report is written");
    }
}

fn median(times: &mut [f64; BATCHES]) -> f64 {
    times.sort_by(f64::total_cmp);
    times[BATCHES / 2]
}

fn checked_buffers(regex: &Regex, text: &str) -> (CaptureLocations, String) {
    let pattern = regex.as_str();
    assert!(regex.is_match(text), "/{pattern}/");
    assert_eq!(regex.find(text).map(Match::end), Some(BYTES), "/{pattern}/");
    let mut slots = regex.capture_locations();
    let mut out = String::with_capacity(BYTES);
    let mut limits = MatchLimits::default();
    let expected = regex.find(text).map(Match::range);
    assert_eq!(
        regex
            .try_find(text, &mut limits)
            .expect("span")
            .map(Match::range),
        expected
    );
    assert_eq!(
        regex
            .try_captures_read(&mut slots, text, &mut limits)
            .expect("offsets")
            .map(Match::range),
        expected
    );
    assert!(
        regex
            .try_find_iter(text, &mut limits)
            .map(|m| m.expect("span").range())
            .eq(regex.find_iter(text).map(Match::range))
    );
    assert!(
        regex
            .try_captures_iter(text, &mut limits)
            .map(|m| m.expect("groups").get(0).map(Match::range))
            .eq(regex
                .captures_iter(text)
                .map(|m| m.get(0).map(Match::range)))
    );
    regex
        .try_replace_all_into(text, "-", &mut out, BYTES, &mut limits)
        .expect("output");
    assert_eq!(out, regex.replace_all(text, "-"));
    (slots, out)
}

fn main() {
    // Cargo adds the option `--bench`.
    let filters = std::env::args()
        .skip(1)
        .filter(|argument| !argument.starts_with("--"))
        .collect();
    let mut bench = Bench { filters, way: "" };
    for (way, pattern, filler, end) in [
        ("literal", "needle", "an item ", "needle"),
        ("runs", "^[a-z]+$", "abcdefgh", "z"),
        ("one-pass", r"(\d+)-(\d+)", "an item ", "12-345"),
        ("bits", "(a|ab)(c|bcd)", "an item ", "abcd"),
        ("ordered", r"\b(a|ab)(c|bcd)\b", "an item ", " abcd"),
    ] {
        let mut text = filler.repeat(BYTES / filler.len());
        text.truncate(BYTES - end.len());
        text.push_str(end);
        let regex = Regex::new(pattern).expect("every measured pattern compiles");
        let (mut slots, mut out) = checked_buffers(&regex, &text);
        bench.way = way;
        bench.time("compile", || Regex::new(black_box(pattern)));
        bench.time("is_match", || regex.is_match(black_box(&text)));
        bench.time("captures_read", || {
            regex
                .captures_read(&mut slots, black_box(&text))
                .map(Match::end)
        });
        bench.time("replace_all", || {
            regex.replace_all(black_box(&text), "-").len()
        });
        bench.time("try_find", || {
            regex.try_find(black_box(&text), &mut MatchLimits::default())
        });
        bench.time("try_find_iter", || {
            regex
                .try_find_iter(black_box(&text), &mut MatchLimits::default())
                .map(|m| m.map(|_| 1))
                .sum::<Result<usize, _>>()
        });
        bench.time("try_captures_read", || {
            regex
                .try_captures_read(&mut slots, black_box(&text), &mut MatchLimits::default())
                .map(|m| m.map(Match::end))
        });
        bench.time("try_captures_iter", || {
            regex
                .try_captures_iter(black_box(&text), &mut MatchLimits::default())
                .map(|m| m.map(|_| 1))
                .sum::<Result<usize, _>>()
        });
        bench.time("try_replace_all_into", || {
            out.clear();
            regex
                .try_replace_all_into(
                    black_box(&text),
                    "-",
                    &mut out,
                    BYTES,
                    &mut MatchLimits::default(),
                )
                .map(|()| out.len())
        });
    }
}
