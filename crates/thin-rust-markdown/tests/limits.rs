// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Each limit accepts its last input and refuses the first one beyond it.

#![forbid(unsafe_code)]

use thin_rust_error::ErrorValue;
use thin_rust_markdown::{Limits, MarkdownError, parse};
use thin_rust_testkit::error_capture::Capture;

const WIDE: Limits = Limits {
    length: 100,
    depth: 100,
    definitions: 100,
    nodes: 100,
};

fn refusal(source: &str, limits: Limits) -> Option<MarkdownError> {
    parse(source, limits, |_| None::<&str>).err()
}

#[test]
fn the_length_limit_counts_bytes() {
    let limits = Limits { length: 4, ..WIDE };
    assert_eq!(refusal("a\u{e9}b", limits), None);
    assert_eq!(
        refusal("a\u{e9}bc", limits),
        Some(MarkdownError::InputTooLong {
            length: 5,
            limit: 4
        })
    );
}

#[test]
fn the_depth_limit_counts_blocks_and_inlines_together() {
    let limits = Limits { depth: 4, ..WIDE };
    // A quote, a paragraph, emphasis and strong emphasis.
    assert_eq!(refusal("> *a **b***", limits), None);
    assert_eq!(
        refusal("> *a **b ~c~***", limits),
        Some(MarkdownError::TooDeep {
            offset: 9,
            limit: 4
        })
    );
    // A list and an item are two nodes.
    assert_eq!(
        refusal("- - > a", limits),
        Some(MarkdownError::TooDeep {
            offset: 4,
            limit: 4
        })
    );
}

#[test]
fn the_definition_limit_counts_a_repeated_label() {
    let limits = Limits {
        definitions: 2,
        ..WIDE
    };
    assert_eq!(refusal("[a]: b\n[a]: c\n", limits), None);
    assert_eq!(
        refusal("[a]: b\n[a]: c\n\n> [d]: e", limits),
        Some(MarkdownError::TooManyDefinitions {
            offset: 17,
            limit: 2
        })
    );
}

#[test]
fn the_node_limit_counts_the_cells_that_fill_up_a_row() {
    // A table, two rows and four cells, two of which hold text.
    let source = "a|b\n-|:-\nc";
    let limits = |nodes| Limits { nodes, ..WIDE };
    assert_eq!(refusal(source, limits(10)), None);
    assert_eq!(
        refusal(source, limits(9)),
        Some(MarkdownError::TooManyNodes {
            offset: source.len(),
            limit: 9
        })
    );
    assert_eq!(
        refusal("a\n\nb\n\nc", limits(2)),
        Some(MarkdownError::TooManyNodes {
            offset: 6,
            limit: 2
        })
    );
}

#[test]
fn a_refusal_reports_its_fields_and_a_message() {
    for (error, code, fields, message) in [
        (
            MarkdownError::InputTooLong {
                length: 5,
                limit: 4,
            },
            "markdown-input-too-long",
            [("length", 5), ("limit", 4)],
            "source of 5 bytes exceeds the limit of 4",
        ),
        (
            MarkdownError::TooDeep {
                offset: 6,
                limit: 3,
            },
            "markdown-too-deep",
            [("offset", 6), ("limit", 3)],
            "more than 3 nodes are open at byte 6",
        ),
        (
            MarkdownError::TooManyDefinitions {
                offset: 7,
                limit: 2,
            },
            "markdown-too-many-definitions",
            [("offset", 7), ("limit", 2)],
            "more than 2 link reference definitions at byte 7",
        ),
        (
            MarkdownError::TooManyNodes {
                offset: 8,
                limit: 1,
            },
            "markdown-too-many-nodes",
            [("offset", 8), ("limit", 1)],
            "more than 1 nodes at byte 8",
        ),
    ] {
        let capture = Capture::read(&error);
        assert_eq!(capture.code, code);
        for (field, value) in fields {
            assert!(
                matches!(
                    capture.field(field),
                    ErrorValue::ByteCount(found) | ErrorValue::Unsigned(found) if found == value
                ),
                "{field} of {code}"
            );
        }
        assert_eq!(error.to_string(), message);
    }
}
