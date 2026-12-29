// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Route paths with a pattern set, and refuse a decision that exceeds its work
//! allowance. The set compiles once and matches each candidate without allocating.

#![forbid(unsafe_code)]
#![expect(
    clippy::expect_used,
    reason = "the example's patterns and allowance are fixed and valid by construction"
)]

use thin_rust_glob::{CompiledGlob, CompiledGlobSet, MatchError, Mode};

fn main() {
    let routes = CompiledGlobSet::compile(&["docs/**", "src/**/*.rs", "*.toml"], Mode::Path)
        .expect("the example patterns are valid");
    let mut workspace = [0; 3];

    let report = routes
        .match_literal("src/lib/main.rs", 1_000, &mut workspace)
        .expect("the allowance covers one short candidate");
    assert_eq!(report.indices, [1]);

    let report = routes
        .match_literal("Cargo.toml", 1_000, &mut workspace)
        .expect("the allowance covers one short candidate");
    assert_eq!(report.indices, [2]);

    let single = CompiledGlob::compile("a*b", Mode::Text).expect("the pattern is valid");
    let refused = single.match_literal("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaac", 3);
    assert!(matches!(refused, Err(MatchError::WorkExceeded { .. })));
}
