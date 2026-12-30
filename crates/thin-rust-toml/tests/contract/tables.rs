// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The rules on names. Each document that the reader refuses for a conflict is
//! also refused by the writer, at the event that completes the key.

use crate::{READ, WRITE, accepted, error, read, round_trip, write};
use std::collections::BTreeSet;
use thin_rust_testkit::rng::SplitMix64;
use thin_rust_toml::{Kind, Reader, WriteError};

/// A second use of a name that the rules admit.
#[test]
fn an_existing_name_is_entered_or_defined_once() {
    for document in [
        // A header enters each sort of table on its way.
        "[a.b]\n[a.c]",
        "[a]\n[a.b]",
        "a.b = 1\n[a.c]",
        "[[a]]\n[a.b]",
        "[a.b]\n[[a.c]]",
        "[a]\n[[a.b]]",
        "a.b = 1\n[[a.c]]",
        "[[a]]\n[[a.b]]",
        "[[a]]\n[a.b]\n[a.b.c]\n[[a.b.d]]",
        // It defines a table that so far was only on the way.
        "[a.b]\n[a]",
        "[a.b.c]\n[a.b]\n[a]",
        "[[a.b]]\n[a]",
        "[a.b.c]\n[a]\nd = 1\n[a.b]",
        // Each element of an array of tables starts without names.
        "[[a]]\nb = 1\n[a.c]\n[[a]]\nb = 1\n[a.c]",
        "[[a]]\n[[a.b]]\nc = 1\n[[a.b]]\nc = 1\n[[a]]\n[a.b]",
        // A dotted key enters the tables of other dotted keys.
        "a.b = 1\na.c = 2",
        "a.b.c = 1\nb = 1\na.b.d = 2\na.e = 3",
        "[t]\na.b = 1\n[u]\na.b = 1",
        "a = {b.c = 1, b.d = 2}",
        // An inline table has names of its own.
        "a = {b = 1}\nb = 2",
        "a = {a = {a = 1}, b = {a = 1}}",
        "a = [{b = 1}, {b = 1}]\nb = [{b = {}}]",
        // Names differ by their characters.
        "a = 1\nA = 2\n\"\" = 3\n\"a \" = 4\n\"\\u0000\" = 5",
        "\"\u{e9}\" = 1\n\"e\u{301}\" = 2",
    ] {
        round_trip(document);
    }
}

/// Each pair of definitions that the rules refuse: what comes before, the
/// statement in conflict and the place of the segment in the whole.
#[test]
fn a_name_in_conflict_is_refused() {
    let cases: &[(&str, &str, usize, usize, usize)] = &[
        // A header that passes a value.
        ("a = 1\n", "[a.b]", 7, 2, 2),
        ("a = []\n", "[a.b]", 8, 2, 2),
        ("a = {}\n", "[a.b]", 8, 2, 2),
        ("a = 1\n", "[[a.b]]", 8, 2, 3),
        ("a.b = 1\n", "[a.b.c]", 11, 2, 4),
        // A header that ends at a name in use.
        ("[a]\n", "[a]", 5, 2, 2),
        ("[a.b]\n[a]\n", "[a]", 11, 3, 2),
        ("a.b = 1\n", "[a]", 9, 2, 2),
        ("[[a]]\n", "[a]", 7, 2, 2),
        ("a = 1\n", "[a]", 7, 2, 2),
        ("a = {}\n", "[a]", 8, 2, 2),
        ("[a.b]\n", "[[a]]", 8, 2, 3),
        ("[a]\n", "[[a]]", 6, 2, 3),
        ("a.b = 1\n", "[[a]]", 10, 2, 3),
        ("a = []\n", "[[a]]", 9, 2, 3),
        ("[[a]]\n[a.b]\n", "[a.b]", 15, 3, 4),
        // A dotted key that passes a name in use.
        ("a = 1\n", "a.b = 2", 6, 2, 1),
        ("a = {}\n", "a.b = 1", 7, 2, 1),
        ("a.b = 1\n", "a.b.c = 2", 10, 2, 3),
        ("[a.b.c]\n[a]\n", "b.d = 1", 12, 3, 1),
        ("[a.b]\n[a]\n", "b.c = 1", 10, 3, 1),
        ("[[a.b]]\n[a]\n", "b.c = 1", 12, 3, 1),
        // A key that ends at a name in use.
        ("a = 1\n", "a = 2", 6, 2, 1),
        ("a.b = 1\n", "a = 2", 8, 2, 1),
        ("[a.b.c]\n[a]\n", "b = 1", 12, 3, 1),
        ("[a.b]\n[a]\n", "b = 1", 10, 3, 1),
        ("[[a.b]]\n[a]\n", "b = 1", 12, 3, 1),
        // Inline tables.
        ("a = {b = 1, ", "b = 2", 12, 1, 13),
        ("a = {b = {}, ", "b.c = 1", 13, 1, 14),
        ("a = {b.c = 1, ", "b = 2", 14, 1, 15),
        ("a = [{b = 1}, {b = 1, ", "b = 1", 22, 1, 23),
        ("a = {b = {c = 1}, ", "b = 1", 18, 1, 19),
        // One name in different forms.
        ("a = 1\n", "\"\\u0061\" = 2", 6, 2, 1),
        ("'a' = 1\n", "[ \"\\x61\" ]", 10, 2, 3),
        ("\"\" = 1\n", "'' = 2", 7, 2, 1),
    ];
    for &(before, statement, offset, line, column) in cases {
        let document = format!("{before}{statement}");
        let (events, found) = read(document.as_bytes(), READ);
        let expected = error(Kind::Conflict, offset, line, column);
        assert_eq!(found, Some(expected), "in {document:?}");

        // The writer gets the statement as well, and its key is complete at the
        // last event: the end of a header or an integer.
        let statement = accepted(statement);
        let events = events.iter().chain(&statement);
        let events: Vec<_> = events.map(|located| located.event).collect();
        let expected = WriteError {
            kind: Kind::Conflict,
            index: events.len() as u64 - 1,
        };
        assert_eq!(
            write(&events, WRITE).1,
            Err(expected),
            "writing {document:?}"
        );
    }
}

/// The search tree of one table finds each earlier name and no other, for
/// names that share long starts, extend one another and differ in any bit.
#[test]
fn a_repeated_name_is_found_among_many() {
    let parts = ["a", "b", "aa", "é", "\u{0}", "\u{80}", "~", " "];
    let mut random = SplitMix64::new(7);
    for _ in 0..40 {
        let mut names = BTreeSet::new();
        let mut document = String::new();
        loop {
            let length = random.below_usize(7);
            let name: String = (0..length)
                .map(|_| parts[random.below_usize(parts.len())])
                .collect();
            let start = document.len();
            thin_rust_toml::push_string(&mut document, &name);
            document.push_str(" = 1\n");
            let repeated = !names.insert(name);
            let mut reader = Reader::new(document.as_bytes(), READ);
            let end = loop {
                match reader.next_event() {
                    Ok(Some(_)) => {}
                    Ok(None) => break None,
                    Err(error) => break Some((error.kind, error.offset)),
                }
            };
            assert_eq!(
                end,
                repeated.then_some((Kind::Conflict, start)),
                "{document:?}"
            );
            if repeated || names.len() == 60 {
                break;
            }
        }
    }
}
