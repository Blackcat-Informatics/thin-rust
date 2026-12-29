// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Strings that match a regular expression.
//!
//! The matcher of `thin-rust-regex` judges each string. It compiles the pattern
//! to a program of its own, so it does not repeat the walk of the generator.
//! The pinned strings are what the generator that this one was moved from
//! printed for the same patterns and seeds.

#![forbid(unsafe_code)]
#![expect(clippy::expect_used, clippy::panic, reason = "a case fails by a panic")]

use std::collections::BTreeSet;

use thin_rust_regex::Regex;
use thin_rust_testkit::prop::prelude::*;
use thin_rust_testkit::prop::string::{regex, string_regex};
use thin_rust_testkit::prop::{Choices, Failure, Runner, seed_for};

/// `count` strings from the seed of the pattern, and the choices behind them.
fn draw(pattern: &str, count: usize) -> (Vec<String>, String) {
    let strategy = regex(pattern);
    let mut choices = Choices::random(seed_for(pattern));
    let drawn = (0..count)
        .map(|_| strategy.generate(&mut choices).expect("a string"))
        .collect();
    (drawn, choices.to_hex())
}

/// The matcher of the entire pattern. An outer group keeps an alternation whole.
fn whole(pattern: &str) -> Regex {
    Regex::new(&format!(r"\A(?:{pattern})\z")).expect("the matcher takes the pattern")
}

/// What a run reports that fails on each string of `limit` bytes or more.
fn failure(name: &str, pattern: &str, limit: usize) -> String {
    let runner = Runner::with_seed(Config::default(), name, seed_for(name));
    let result = runner.run(&regex(pattern), |text| {
        prop_assert!(text.len() < limit, "{} bytes", text.len());
        Ok(())
    });
    match result {
        Err(Failure::Failed(case)) => format!(
            "seed {:#x}, {} passed, {} shrinks to {} from {}: {}",
            case.seed, case.passed, case.shrinks, case.minimal, case.choices_hex, case.message
        ),
        other => panic!("{name}: expected a failed case, got {other:?}"),
    }
}

fn each_string_matches_the_entire_pattern() {
    for pattern in [
        r"\PC*",
        "-?[0-9]{1,6}",
        ".{0,64}",
        "[a-z0-9]{1,5}(/[a-z0-9]{1,5}){0,3}",
        r"[a-zA-Z0-9 ?<>{}().*+/^!|:_@-]{0,80}",
        r"\p{Lu}\d\w\s",
        "cat|dog|(?i:ox)",
        "(a|b||cd)+e?",
        "(?:x{2}){3}|",
        "^[0-9]+$",
        "^(?:^a|b)(?:c$|d)$",
        "(?m)^a$",
        "(?:^a)?b",
        "",
    ] {
        let matcher = whole(pattern);
        for text in draw(pattern, 2_000).0 {
            assert!(matcher.is_match(&text), "/{pattern}/ gave {text:?}");
        }
    }
}

fn each_choice_of_a_pattern_is_reached() {
    let distinct = |pattern| -> BTreeSet<String> { draw(pattern, 10_000).0.into_iter().collect() };
    let set = |texts: &[&str]| texts.iter().map(|&text| text.to_owned()).collect();
    assert_eq!(distinct("[a-ce]"), set(&["a", "b", "c", "e"]));
    assert_eq!(
        distinct("cat|dog|(?i:ox)"),
        set(&["cat", "dog", "OX", "Ox", "oX", "ox"])
    );
    assert_eq!(distinct("a{2,4}"), set(&["aa", "aaa", "aaaa"]));
    let lengths =
        |pattern| -> BTreeSet<usize> { distinct(pattern).iter().map(String::len).collect() };
    assert_eq!(lengths("b*"), (0..=32).collect());
    assert_eq!(lengths("b+"), (1..=32).collect());
    assert_eq!(lengths("b{3,}"), (3..=35).collect());
}

fn a_part_that_cannot_hold_is_refused_and_its_neighbor_is_not() {
    for (refused, neighbor, reason) in [
        (r"\bword\b", "word", "WordEdge cannot be generated"),
        (
            "a^b",
            "^ab",
            "InputStart cannot be generated away from the start",
        ),
        (
            "a$b",
            "ab$",
            "InputEnd cannot be generated away from the end",
        ),
        ("a?^b", "^a?b", "away from the start"),
        ("(?:^a){2}", "^a{2}", "away from the start"),
        ("(?:a$)*", "a*$", "away from the end"),
        (r"[^\s\S]", r"[^\S]", "a character class matches nothing"),
        ("(unclosed", "(closed)", "regular expression at byte"),
    ] {
        let error = string_regex(refused).expect_err(refused).to_string();
        assert!(error.contains(reason), "{error}");
        assert!(error.contains(&format!("/{refused}/")), "{error}");
        string_regex(neighbor).expect(neighbor);
    }
}

fn a_fixed_seed_gives_the_pinned_strings_and_failures() {
    let owned = |texts: &[&str]| {
        texts
            .iter()
            .map(|&text| text.to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        draw("cat|dog|(?i:ox)", 5),
        (
            owned(&["OX", "oX", "cat", "cat", "cat"]),
            "020000020100000000".to_owned()
        )
    );
    assert_eq!(
        draw(".{0,3}", 5),
        (
            owned(&[
                "\u{a8737}\u{5ed5a}\u{ad697}",
                "缬\u{1054d2}",
                "",
                "\u{eef6b}\u{a6e16}\u{5a54e}",
                "籊"
            ]),
            "010a7f360105e559010ace9601007f2b01104cd10000010ee76a010a661501059d4d01007c4900"
                .to_owned()
        )
    );
    assert_eq!(
        draw("[a-c]{2,6}-[0-9]+", 2).0,
        ["aaabc-927", "bcaba-25992502053"]
    );
    assert_eq!(
        failure("long", "[a-c]{2,6}-[0-9]+", 6),
        r#"seed 0x568879966ea148f3, 0 passed, 6 shrinks to "aa-000" from 000000000100010000: 6 bytes"#
    );
    assert_eq!(
        failure("branch", "x|(?:ab|cd)*|y{3}", 4),
        r#"seed 0x8165ae2164b9c23b, 0 passed, 1 shrinks to "abab" from 010100010000: 4 bytes"#
    );
}

fn any_bytes_drive_the_generator_within_its_pattern() {
    let pattern = "[x-z]{2,3}|é+";
    let (strategy, matcher) = (regex(pattern), whole(pattern));
    assert_eq!(strategy.pattern(), pattern);
    let mut source = Choices::random(seed_for("bytes"));
    let bytes = prop::collection::bytes(24);
    for _ in 0..2_000 {
        let bytes = bytes.generate(&mut source).expect("bytes");
        let text = strategy
            .generate(&mut Choices::from_bytes(&bytes))
            .expect("any bytes give a string");
        assert!(matcher.is_match(&text), "{bytes:?} gave {text:?}");
    }
    // Without bytes each draw is zero, the simplest value.
    let simplest = strategy.generate(&mut Choices::from_bytes(&[]));
    assert_eq!(simplest.as_deref(), Ok("xx"));
}

fn any_string_holds_no_control_character() {
    let strategy = any::<String>();
    let mut choices = Choices::random(seed_for("any"));
    let texts: Vec<String> = (0..2_000)
        .map(|_| strategy.generate(&mut choices).expect("a string"))
        .collect();
    assert!(texts.iter().any(|text| !text.is_ascii()));
    assert!(texts.iter().any(String::is_empty));
    assert!(!texts.iter().any(|text| text.contains(char::is_control)));
}

thin_rust_testkit::harness_main!(
    each_string_matches_the_entire_pattern,
    each_choice_of_a_pattern_is_reached,
    a_part_that_cannot_hold_is_refused_and_its_neighbor_is_not,
    a_fixed_seed_gives_the_pinned_strings_and_failures,
    any_bytes_drive_the_generator_within_its_pattern,
    any_string_holds_no_control_character
);
