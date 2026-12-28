// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Take a record apart, run a pattern from outside under a budget, and find the
//! place of a mistake in one.

#![forbid(unsafe_code)]

use thin_rust_regex::{Match, MatchLimits, Regex, RegexBuilder, ReplaceError, escape};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let entry = Regex::new(r"(?<day>\d{4}-\d\d)\s+(?<name>\p{L}+)")?;
    let text = "2026-12 Zoë, 2027-01 Ada";
    let mut budget = MatchLimits::default();
    let names: Vec<_> = entry
        .try_captures_iter(text, &mut budget)
        .map(|found| found.map(|caps| caps.name("name").map(Match::as_str)))
        .collect::<Result<_, _>>()?;
    assert_eq!(names, [Some("Zoë"), Some("Ada")]);
    let mut output = String::from("Names: ");
    let template = "$name ($day)";
    let expected = "Zoë (2026-12), Ada (2027-01)";
    entry.try_replace_all_into(text, template, &mut output, expected.len(), &mut budget)?;
    assert_eq!(output, format!("Names: {expected}"));
    let before = budget.steps;
    assert!(matches!(
        entry.try_replace_all_into(text, template, &mut output, expected.len() - 1, &mut budget),
        Err(ReplaceError::Output { .. })
    ));
    assert_eq!(output, format!("Names: {expected}"));
    assert!(budget.steps < before);
    assert!(Regex::new(&escape("1+1=2?"))?.is_match("is 1+1=2?"));

    // A backtracking engine takes exponential time for this pattern.
    let given = RegexBuilder::new("^(a|a)*$").size_limit(1 << 16).build()?;
    let long = "a".repeat(10_000) + "b";
    let mut limits = MatchLimits {
        steps: 200_000,
        states: 64,
    };
    assert_eq!(given.try_is_match(&long, &mut limits), Ok(false));
    // The next search goes over what is left and is refused.
    limits.steps = 100;
    assert!(given.try_is_match(&long, &mut limits).is_err());

    assert_eq!(
        Regex::new("é(a|b").map_err(|error| error.offset()).err(),
        Some(Some(2))
    );
    Ok(())
}
