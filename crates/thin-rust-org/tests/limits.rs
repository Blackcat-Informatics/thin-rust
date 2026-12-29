// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Each limit accepts its value and refuses the next one.

#![forbid(unsafe_code)]

use thin_rust_error::ErrorValue;
use thin_rust_org::{Limits, OrgError, parse};
use thin_rust_testkit::error_capture::Capture;

const WIDE: Limits = Limits {
    length: 100,
    occurrences: 100,
    level: 100,
    task_words: 8,
    task_word_length: 8,
};

fn refusal(source: &str, words: &[&str], limits: Limits) -> Option<OrgError> {
    parse(source, words, limits).err()
}

#[test]
fn the_length_limit_counts_bytes_with_the_byte_order_mark() {
    let limits = Limits { length: 6, ..WIDE };
    assert_eq!(refusal("\u{feff}a\u{e9}", &[], limits), None);
    assert_eq!(
        refusal("\u{feff}a\u{e9}b", &[], limits),
        Some(OrgError::InputTooLong {
            length: 7,
            limit: 6
        })
    );
}

#[test]
fn the_occurrence_limit_counts_each_event() {
    let limits = Limits {
        occurrences: 3,
        ..WIDE
    };
    // The mark, a heading and its title.
    assert_eq!(refusal("\u{feff}* a", &[], limits), None);
    assert_eq!(
        refusal("\u{feff}* a\nb", &[], limits),
        Some(OrgError::TooManyOccurrences {
            offset: 7,
            limit: 3
        })
    );
    // A block counts each of its lines.
    assert_eq!(refusal("#+begin_a\nb\n#+end_a", &[], limits), None);
    assert_eq!(
        refusal("#+begin_a\nb\nc\n#+end_a", &[], limits),
        Some(OrgError::TooManyOccurrences {
            offset: 14,
            limit: 3
        })
    );
}

#[test]
fn the_level_limit_counts_stars() {
    let limits = Limits { level: 2, ..WIDE };
    assert_eq!(refusal("** a", &[], limits), None);
    assert_eq!(
        refusal("** a\n*** b", &[], limits),
        Some(OrgError::HeadingTooDeep {
            offset: 5,
            limit: 2
        })
    );
    // Stars that begin no heading have no level.
    assert_eq!(refusal("***", &[], limits), None);
}

#[test]
fn the_task_word_limit_counts_the_list() {
    let limits = Limits {
        task_words: 2,
        ..WIDE
    };
    assert_eq!(refusal("", &["A", "B"], limits), None);
    assert_eq!(
        refusal("", &["A", "B", "C"], limits),
        Some(OrgError::TooManyTaskWords { count: 3, limit: 2 })
    );
}

#[test]
fn a_task_word_has_at_least_one_byte_and_at_most_the_limit() {
    let limits = Limits {
        task_word_length: 2,
        ..WIDE
    };
    assert_eq!(refusal("", &["A", "\u{e9}"], limits), None);
    for (word, length) in [("", 0), ("a\u{e9}", 3)] {
        assert_eq!(
            refusal("", &["A", word], limits),
            Some(OrgError::TaskWordLength {
                index: 1,
                length,
                limit: 2
            })
        );
    }
}

#[test]
fn an_undecided_form_reports_its_offset() {
    for (source, code) in [
        ("x\n:a:\n:end:", "org-undecided-drawer-name"),
        ("x\n#+\u{e9}: v", "org-undecided-directive-name"),
    ] {
        let error = refusal(source, &[], WIDE).expect("a refusal");
        let capture = Capture::read(&error);
        assert_eq!(capture.code, code);
        assert!(matches!(capture.field("offset"), ErrorValue::ByteCount(2)));
    }
}

#[test]
fn a_refusal_reports_its_fields() {
    let error = OrgError::TooManyOccurrences {
        offset: 7,
        limit: 3,
    };
    let capture = Capture::read(&error);
    assert_eq!(capture.code, "org-too-many-occurrences");
    assert!(matches!(capture.field("offset"), ErrorValue::ByteCount(7)));
}
