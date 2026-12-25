// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The ranges read from a predicate, and what a sweep accepts and refuses.

#![forbid(unsafe_code)]

#[cfg(not(target_arch = "wasm32"))]
mod support;

use thin_rust_testkit::scalars::{self, Sweep, all_scalars, derived_ranges};

fn ranges_are_read_off_the_predicate_and_split_at_the_surrogate_gap() {
    assert_eq!(derived_ranges(|c| c.is_ascii_digit()), [(0x30, 0x39)]);
    assert_eq!(
        derived_ranges(|c| ('\u{d7ff}'..='\u{e000}').contains(&c)),
        [(0xd7ff, 0xd7ff), (0xe000, 0xe000)]
    );
    assert_eq!(derived_ranges(|_| false), []);
}

fn every_scalar_is_enumerated_once() {
    assert_eq!(all_scalars().count(), 0x0011_0000 - 0x800);
}

/// A sweep of a scanner that joins digits and splits at a space, beside two
/// scanners that are wrong at one boundary each.
fn digit_sweep(scan: fn(&str) -> Vec<String>) -> usize {
    let sweep = Sweep {
        cited: "digits",
        probe: Box::new(|c| format!("1{c}2")),
        admits: Box::new(|c| c.is_ascii_digit()),
        joined: Box::new(|c| vec![format!("1{c}2")]),
        separated: Some(Box::new(|_| vec!["1".to_owned(), "2".to_owned()])),
    };
    scalars::run(scan, &[sweep], &['/', '0', '9', ':', ' '], |c| c == ' ')
}

fn digits(text: &str) -> Vec<String> {
    let runs = text.split(|c: char| !c.is_ascii_digit());
    runs.map(str::to_owned).collect()
}

fn a_correct_scanner_passes_every_probe() {
    assert_eq!(digit_sweep(digits), 5);
}

#[cfg(not(target_arch = "wasm32"))]
fn a_scanner_that_joins_one_scalar_too_many_is_named() {
    let text = support::panic_text(|| {
        digit_sweep(|text| {
            let runs = text.split(|c: char| !c.is_ascii_digit() && c != ':');
            runs.map(str::to_owned).collect()
        });
    });
    assert!(text.contains("U+003A is not admitted by digits"), "{text}");
}

#[cfg(not(target_arch = "wasm32"))]
fn a_scanner_that_stops_one_scalar_early_is_named() {
    let text = support::panic_text(|| {
        digit_sweep(|text| {
            let runs = text.split(|c: char| !('0'..='8').contains(&c));
            runs.map(str::to_owned).collect()
        });
    });
    assert!(text.contains("U+0039 is admitted by digits"), "{text}");
}

thin_rust_testkit::harness_main!(
    ranges_are_read_off_the_predicate_and_split_at_the_surrogate_gap,
    every_scalar_is_enumerated_once,
    a_correct_scanner_passes_every_probe,
    #[cfg(not(target_arch = "wasm32"))]
    a_scanner_that_joins_one_scalar_too_many_is_named,
    #[cfg(not(target_arch = "wasm32"))]
    a_scanner_that_stops_one_scalar_early_is_named,
);
