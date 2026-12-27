// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Patterns that are exponential for a backtracking engine stay in the bound of
//! the README: a search takes at most `I * (n + 2) + 1` steps for a program of
//! `I` instructions and a text of `n` bytes.
//!
//! Source of the expected answers: `I` is counted by hand by the rule of the
//! README. The spans follow from the order of the choices.

#![forbid(unsafe_code)]

use thin_rust_regex::{MatchLimits, Regex};

#[expect(clippy::expect_used, reason = "a refused search fails the test")]
fn found_in_bound(regex: &Regex, text: &str, instructions: usize) -> bool {
    let mut limits = MatchLimits {
        steps: (instructions * (text.len() + 2) + 1) as u64,
        states: 3 * instructions,
    };
    regex
        .try_is_match(text, &mut limits)
        .expect("the bound of the README admits the search")
}

#[test]
fn a_search_stays_in_its_bound() {
    let optional = format!("{}{}", "a?".repeat(40), "a".repeat(40));
    let nested = format!("{}a{}b", "(?:".repeat(20), ")*".repeat(20));
    let conditions = format!("(?:{}a|a)*b", r"\B".repeat(100));
    for (pattern, instructions, end) in [
        ("(a*)*b", 8, "b"),
        ("(a|a)*b", 6, "b"),
        ("(a|aa)+$", 9, ""),
        ("(x+x+)+y|(a+a+)+b", 18, "b"),
        ("(.*)(.*)(.*)(.*)(.*)b", 22, "b"),
        (r"^(([a-z])+.)+\p{Lu}([a-z])+$", 16, "Zz"),
        ("(?:a|ab|aba|b)*?b$", 14, "b"),
        (conditions.as_str(), 106, "b"),
        (nested.as_str(), 42, "b"),
        (optional.as_str(), 121, ""),
    ] {
        // A condition at the start selects the machine that first charges one
        // step for each instruction.
        let counted = Regex::new(&format!(r"\b(?:{pattern})")).unwrap();
        let mut limits = MatchLimits {
            steps: 1,
            states: 1,
        };
        let refused = counted.try_is_match("", &mut limits).unwrap_err();
        assert_eq!(refused.requested, instructions as u64 + 1, "/{pattern}/");
        let regex = Regex::new(pattern).unwrap();
        let text = "a".repeat(1_000);
        if pattern != optional {
            let miss = format!("{text}!");
            assert!(!found_in_bound(&regex, &miss, instructions), "/{pattern}/");
            assert!(regex.find(&miss).is_none(), "/{pattern}/");
        }
        let hit = text + end;
        assert!(found_in_bound(&regex, &hit, instructions), "/{pattern}/");
        let whole = regex.captures(&hit).unwrap().get(0).unwrap().range();
        let last = if pattern == optional { 80 } else { hit.len() };
        assert_eq!(whole, 0..last, "/{pattern}/");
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
