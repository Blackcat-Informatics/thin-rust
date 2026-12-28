// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Time the public operations on one pattern for each way of a search.
//!
//! Each benchmark is named `regex/<operation>/<way>`. A literal and anchored runs
//! need no program, `one-pass` writes its groups in one walk, `bits` holds its
//! states in one word for a Boolean search, and `ordered` takes the general
//! machine. The text has 4,096 bytes and its match at the end. Each answer is
//! checked before it is timed.

#![forbid(unsafe_code)]
#![expect(
    clippy::expect_used,
    reason = "a benchmark stops when one of its fixed patterns is refused"
)]

use std::time::Duration;

use thin_rust_regex::{CaptureLocations, Match, MatchLimits, Regex};
use thin_rust_testkit::bench::{
    Bench, BenchmarkId, Throughput, bench_group, bench_main, black_box,
};

const BYTES: usize = 4096;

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

fn operations(c: &mut Bench) {
    let mut group = c.benchmark_group("regex");
    group.sample_size(25);
    group.warm_up_time(Duration::from_millis(100));
    group.measurement_time(Duration::from_millis(200));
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
        group.throughput(Throughput::Elements(1));
        group.bench_function(BenchmarkId::new("compile", way), |b| {
            b.iter(|| Regex::new(black_box(pattern)));
        });
        group.throughput(Throughput::Bytes(BYTES as u64));
        group.bench_function(BenchmarkId::new("is_match", way), |b| {
            b.iter(|| regex.is_match(black_box(&text)));
        });
        group.bench_function(BenchmarkId::new("captures_read", way), |b| {
            b.iter(|| {
                regex
                    .captures_read(&mut slots, black_box(&text))
                    .map(Match::end)
            });
        });
        group.bench_function(BenchmarkId::new("replace_all", way), |b| {
            b.iter(|| regex.replace_all(black_box(&text), "-").len());
        });
        group.bench_function(BenchmarkId::new("try_find", way), |b| {
            b.iter(|| regex.try_find(black_box(&text), &mut MatchLimits::default()));
        });
        group.bench_function(BenchmarkId::new("try_find_iter", way), |b| {
            b.iter(|| {
                regex
                    .try_find_iter(black_box(&text), &mut MatchLimits::default())
                    .map(|m| m.map(|_| 1))
                    .sum::<Result<usize, _>>()
            });
        });
        group.bench_function(BenchmarkId::new("try_captures_read", way), |b| {
            b.iter(|| {
                regex.try_captures_read(&mut slots, black_box(&text), &mut MatchLimits::default())
            });
        });
        group.bench_function(BenchmarkId::new("try_captures_iter", way), |b| {
            b.iter(|| {
                regex
                    .try_captures_iter(black_box(&text), &mut MatchLimits::default())
                    .map(|m| m.map(|_| 1))
                    .sum::<Result<usize, _>>()
            });
        });
        group.bench_function(BenchmarkId::new("try_replace_all_into", way), |b| {
            b.iter(|| {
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
        });
    }
    group.finish();
}

bench_group!(benches, operations);
bench_main!(benches);
