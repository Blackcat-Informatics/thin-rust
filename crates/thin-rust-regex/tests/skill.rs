// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The examples of the `thin-rust-regex` skill, run against the crate.

#![forbid(unsafe_code)]

use thin_rust_regex::{Error, MatchLimits, Regex, ReplaceError};

#[test]
fn bounded_search_and_replacement_refuse_and_keep_the_destination() -> Result<(), Error> {
    let pattern = Regex::new(r"(?<item>[a-z]+)-(?<id>\d+)")?;
    let mut limits = MatchLimits::default();
    assert_eq!(pattern.try_is_match("item-42", &mut limits), Ok(true));

    let mut out = String::from("prefix/");
    let refused = pattern.try_replace_all_into("a-1 b-2", "$id", &mut out, 2, &mut limits);
    assert!(matches!(
        refused,
        Err(ReplaceError::Output { limit: 2, .. })
    ));
    assert_eq!(out, "prefix/");
    Ok(())
}

#[test]
fn lookaround_and_backreference_are_refused_with_an_offset() {
    assert_eq!(
        Regex::new("(?=a)").err(),
        Some(Error::Syntax {
            offset: 2,
            reason: "unknown or duplicate mode"
        })
    );
    assert_eq!(
        Regex::new(r"(a)\1").err(),
        Some(Error::Syntax {
            offset: 3,
            reason: "unrecognized escape"
        })
    );
}

#[test]
fn a_shared_budget_refuses_the_walk_once_and_then_ends() -> Result<(), Error> {
    let pattern = Regex::new("a")?;
    let text = "a".repeat(1_000);
    let mut limits = MatchLimits {
        steps: 5_000,
        states: 1,
    };
    let count = pattern
        .try_find_iter(&text, &mut limits)
        .try_fold(0_usize, |count, found| found.map(|_| count + 1));
    assert_eq!(count, Ok(1_000));

    let mut tight = MatchLimits {
        steps: 10,
        states: 1,
    };
    let items: Vec<_> = pattern.try_find_iter(&text, &mut tight).collect();
    assert_eq!(items.iter().filter(|item| item.is_err()).count(), 1);
    assert!(items.last().is_some_and(Result::is_err));
    Ok(())
}
