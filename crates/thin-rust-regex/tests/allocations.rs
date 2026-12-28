// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The allocations of every public operation.
//!
//! Each column of the tables is one way of a search. A literal and anchored runs
//! need no storage. `one-pass` stores its groups alone. `bits` tests in one word
//! and stores the paths of the ordered search for a span. `ordered` stores them
//! for both. Source of the counts: the vectors that each way fills, one for each,
//! and one more for each time that one grows.

#![forbid(unsafe_code)]

use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow};
use thin_rust_regex::tree::{Form, Term};
use thin_rust_regex::{
    Match, MatchLimits, Parser, Regex, RegexBuilder, Run, Runs, escape, escape_into, unicode,
};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

const WAYS: [(&str, &str, &str); 5] = [
    ("needle", "a needle, needle", "none"),
    ("^[a-z]+$", "abc", "A"),
    (r"(?<w>[a-z]+)-(\d+)", "ab-12 cd-34", "ab-"),
    ("(a|ab)(c|bcd)", "abcd abcd", "ab"),
    (r"\b(a|ab)(c|bcd)\b", "abcd abcd", "ab"),
];

fn allocations<T>(operation: impl FnOnce() -> T) -> u64 {
    let window = CurrentThreadWindow::open();
    drop(operation());
    window.close().allocations
}

type Operation = fn(&Regex, &str);

#[expect(clippy::unwrap_used, reason = "a refused pattern fails the test")]
fn check(operations: &[(&str, Operation, [u64; 5])], text_of: fn(usize) -> String) {
    for (way, &(pattern, ..)) in WAYS.iter().enumerate() {
        let regex = Regex::new(pattern).unwrap();
        let text = text_of(way);
        for (name, operation, expected) in operations {
            let counted = allocations(|| operation(&regex, &text));
            assert_eq!(counted, expected[way], "{name} of /{pattern}/");
        }
    }
}

#[test]
fn a_search_allocates_its_paths_and_groups_once() {
    let operations: [(&str, Operation, [u64; 5]); 12] = [
        ("clone", |r, _| drop(r.clone()), [0, 0, 0, 0, 0]),
        ("is_match", |r, t| assert!(r.is_match(t)), [0, 0, 0, 0, 4]),
        (
            "is_match_at",
            |r, t| assert!(r.is_match_at(t, 0)),
            [0, 0, 0, 0, 4],
        ),
        (
            "try_is_match",
            |r, t| assert_eq!(r.try_is_match(t, &mut MatchLimits::default()), Ok(true)),
            [0, 0, 0, 0, 4],
        ),
        ("find", |r, t| assert!(r.find(t).is_some()), [0, 0, 0, 4, 4]),
        (
            "find_at",
            |r, t| assert!(r.find_at(t, 0).is_some()),
            [0, 0, 0, 4, 4],
        ),
        (
            "captures",
            |r, t| assert!(r.captures(t).is_some()),
            [0, 0, 1, 12, 12],
        ),
        (
            "captures_at",
            |r, t| assert!(r.captures_at(t, 0).is_some()),
            [0, 0, 1, 12, 12],
        ),
        (
            "capture_locations",
            |r, _| drop(r.capture_locations()),
            [0, 0, 1, 1, 1],
        ),
        // One storage serves every match of a walk.
        (
            "find_iter",
            |r, t| assert!(r.find_iter(t).count() > 0),
            [0, 0, 0, 4, 4],
        ),
        (
            "split",
            |r, t| assert!(r.split(t).count() > 0),
            [0, 0, 0, 4, 4],
        ),
        (
            "splitn",
            |r, t| assert!(r.splitn(t, 2).count() > 0),
            [0, 0, 0, 4, 4],
        ),
    ];
    check(&operations, |way| WAYS[way].1.to_owned());
    // The length of the text adds none.
    check(&operations, |way| {
        let text = WAYS[way].1;
        if way == 1 {
            text.repeat(500)
        } else {
            format!("{} {text}", "é-".repeat(500))
        }
    });
    // Each match that the caller keeps owns its groups, and the walk ends with
    // one more set of them.
    check(
        &[(
            "captures_iter",
            |r, t| assert!(r.captures_iter(t).count() > 0),
            [0, 0, 3, 14, 14],
        )],
        |way| WAYS[way].1.to_owned(),
    );
}

#[test]
fn reused_locations_allocate_nothing() {
    for (pattern, text, miss) in WAYS {
        let regex = Regex::new(pattern).unwrap();
        let mut slots = regex.capture_locations();
        assert!(regex.captures_read(&mut slots, text).is_some());
        let counted = allocations(|| {
            assert!(regex.captures_read(&mut slots, text).is_some());
            assert!(slots.get(0).is_some());
            let mut limits = MatchLimits::default();
            assert!(
                regex
                    .try_captures_read(&mut slots, text, &mut limits)
                    .unwrap()
                    .is_some()
            );
            assert!(
                regex
                    .try_captures_read_at(&mut slots, miss, 0, &mut limits)
                    .unwrap()
                    .is_none()
            );
            assert!(slots.get(0).is_none());
            assert!(regex.captures_read_at(&mut slots, miss, 0).is_none());
        });
        assert_eq!(counted, 0, "/{pattern}/");
    }
}

#[test]
fn a_replacement_adds_its_output_and_a_miss_adds_nothing() {
    let operations: [(&str, Operation, [u64; 5]); 5] = [
        (
            "replace_literal",
            |r, t| drop(r.replace_literal(t, "x")),
            [1, 1, 1, 5, 5],
        ),
        ("replace", |r, t| drop(r.replace(t, "x")), [1, 1, 1, 5, 5]),
        // The groups of one match are used again for the next.
        (
            "replace_all",
            |r, t| drop(r.replace_all(t, "$1")),
            [1, 1, 2, 13, 13],
        ),
        (
            "replacen",
            |r, t| drop(r.replacen(t, 2, "$1")),
            [1, 1, 2, 13, 13],
        ),
        (
            "replace_with",
            |r, t| drop(r.replace_with(t, |_, out| out.push('x'))),
            [1, 1, 2, 13, 13],
        ),
    ];
    check(&operations, |way| WAYS[way].1.to_owned());
    let misses: [(&str, Operation, [u64; 5]); 1] = [(
        "a miss",
        |r, t| assert_eq!(r.replace_literal(t, "x"), t),
        [0, 0, 0, 4, 4],
    )];
    check(&misses, |way| WAYS[way].2.to_owned());
}

/// The counts hold for these patterns. A longer pattern takes more.
#[test]
fn compiling_allocates_the_tree_and_the_program() {
    for ((pattern, ..), expected) in WAYS.into_iter().zip([6, 7, 24, 23, 22]) {
        assert_eq!(
            allocations(|| Regex::new(pattern).unwrap()),
            expected,
            "/{pattern}/"
        );
        let builder = RegexBuilder::new(pattern);
        assert_eq!(
            allocations(|| builder.build().unwrap()),
            expected,
            "/{pattern}/"
        );
        let with = allocations(|| builder.build_with(Term::least_bytes).unwrap());
        assert_eq!(with, expected, "/{pattern}/");
    }
    assert_eq!(allocations(|| Parser::default().parse("a").unwrap()), 2);
    assert_eq!(allocations(|| Regex::new("*").unwrap_err()), 0);
}

#[test]
fn quoting_allocates_its_output() {
    assert_eq!(allocations(|| escape("plain")), 1);
    // The output grows once for its first backslash.
    assert_eq!(allocations(|| escape("a.b")), 2);
    let mut out = String::with_capacity(8);
    assert_eq!(allocations(|| escape_into("a.b", &mut out)), 0);
}

#[test]
fn reading_a_result_allocates_nothing() {
    let regex = Regex::new(WAYS[2].0).unwrap();
    let found = regex.captures(WAYS[2].1).unwrap();
    let tree = Parser::default().parse("[a-z]").unwrap();
    let mut out = String::with_capacity(16);
    let runs = Runs::new(
        Run {
            set: 0,
            min: 1,
            max: usize::MAX,
        },
        None,
    )
    .unwrap();
    let counted = allocations(|| {
        assert_eq!((regex.as_str().len(), regex.captures_len()), (18, 3));
        assert_eq!(regex.capture_names().flatten().count(), 1);
        assert_eq!((found.len(), found.is_empty()), (3, false));
        assert_eq!(
            (&found[1], found.name("w").map(Match::as_str)),
            ("ab", Some("ab"))
        );
        assert_eq!(
            found.get(2).map(|m| (m.start(), m.end(), m.range())),
            Some((3, 5, 3..5))
        );
        found.expand("$2:${w}", &mut out);
        assert_eq!(out, "12:ab");
        assert_eq!(
            runs.try_match("ab", |_, c| Ok::<_, ()>(c.is_ascii())),
            Ok(true)
        );
        assert!(MatchLimits::default().admit(1, 1).is_ok());
        assert_eq!((tree.most_bytes(), tree.has_conditions()), (Some(1), false));
        let Form::Scalar(set) = tree.form() else {
            panic!("{tree:?}");
        };
        assert!(set.contains('b') && set.ranges() == [(0x61, 0x7A)]);
        assert_eq!(unicode::lookup("IsBasicLatin"), Some((0, 0x7F)));
        assert_eq!(unicode::unicode_version(), (16, 0, 0));
        assert_eq!(
            (unicode::CATEGORIES[0].0, unicode::CASE_VARIANTS[0].0),
            ("C", 0x41)
        );
        assert_eq!(unicode::UNICODE_BLOCKS[0], ("IsBasicLatin", 0, 0x7F));
    });
    assert_eq!(counted, 0);
}
