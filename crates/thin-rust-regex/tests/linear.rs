// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Patterns that are exponential for a backtracking engine stay in the bound of
//! the README: a search takes at most `I * (n + 2) + 1` steps for a program of
//! `I` instructions and a text of `n` bytes.
//!
//! Source of the expected answers: `I` is counted by hand by the rule of the
//! README, one instruction for each character or set, two for each group and
//! each `*`, `+`, `?` or `|`, and one for the end. The spans follow from the
//! order of the choices.

#![forbid(unsafe_code)]

use thin_rust_regex::{MatchLimits, Regex};

#[expect(clippy::expect_used, reason = "a refused search fails the test")]
fn steps(regex: &Regex, text: &str, instructions: usize) -> (bool, u64) {
    let mut limits = MatchLimits {
        steps: (instructions * (text.len() + 2) + 1) as u64,
        states: 3 * instructions,
    };
    let granted = limits.steps;
    let found = regex
        .try_is_match(text, &mut limits)
        .expect("the bound of the README admits the search");
    (found, granted - limits.steps)
}

#[test]
fn steps_grow_with_the_text_alone() {
    let optional = format!("{}{}", "a?".repeat(40), "a".repeat(40));
    let nested = format!("{}a{}b", "(?:".repeat(20), ")*".repeat(20));
    for (pattern, instructions, end) in [
        ("(a*)*b", 9, "b"),
        ("(a|a)*b", 10, "b"),
        ("(a|aa)+$", 10, ""),
        ("(x+x+)+y|(a+a+)+b", 22, "b"),
        ("(.*)(.*)(.*)(.*)(.*)b", 27, "b"),
        (r"^(([a-z])+.)+\p{Lu}([a-z])+$", 21, "Zz"),
        ("(?:a|ab|aba|b)*?b$", 17, "b"),
        (nested.as_str(), 43, "b"),
        (optional.as_str(), 161, ""),
    ] {
        let regex = Regex::new(pattern).unwrap();
        for bytes in [100, 1_000, 10_000] {
            let miss = format!("{}!", "a".repeat(bytes));
            if pattern != optional {
                assert!(!steps(&regex, &miss, instructions).0, "/{pattern}/");
                assert!(regex.find(&miss).is_none(), "/{pattern}/");
            }
            let hit = format!("{}{end}", "a".repeat(bytes));
            assert!(steps(&regex, &hit, instructions).0, "/{pattern}/");
            let whole = regex.captures(&hit).unwrap().get(0).unwrap().range();
            let last = if pattern == optional { 80 } else { hit.len() };
            assert_eq!(whole, 0..last, "/{pattern}/");
        }
    }
}

/// A budget in the middle of the text stops the search with an error and not
/// with an answer.
#[test]
fn a_budget_stops_a_search() {
    let regex = Regex::new("(a*)*b").unwrap();
    let text = "a".repeat(1_000);
    let mut limits = MatchLimits {
        steps: 500,
        states: 27,
    };
    let refused = regex.try_is_match(&text, &mut limits).unwrap_err();
    assert_eq!((refused.steps, refused.maximum_states), (limits.steps, 27));
    assert!(refused.requested > refused.steps && limits.steps < 9);
}
