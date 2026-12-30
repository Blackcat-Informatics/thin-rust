// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use crate::{READ, accepted, error, read, show};
use thin_rust_toml::{Event, Kind};

/// Every event, with its range and decoded text.
#[test]
fn each_part_of_a_document_has_its_event_and_range() {
    let cases: &[(&str, &[&str])] = &[
        ("", &[]),
        (" \t\n\r\n", &[]),
        (
            "# top\n[a . \"b\\u0063\"]\n[['d']] # t\nk.e = 1\n",
            &[
                "comment 0..5",
                "table 6..21",
                "bare 7..8 \"a\"",
                "basic 11..20 \"bc\"",
                "header-end 21..21",
                "array-table 22..29",
                "literal 24..27 \"d\"",
                "header-end 29..29",
                "comment 30..33",
                "pair 34..37",
                "bare 34..35 \"k\"",
                "bare 36..37 \"e\"",
                "integer 40..41",
            ],
        ),
        (
            "a = [ # c\n 1, {b = [], c.d = true # x\n }, ]",
            &[
                "pair 0..1",
                "bare 0..1 \"a\"",
                "[ 4..5",
                "comment 6..9",
                "integer 11..12",
                "{ 14..15",
                "pair 15..16",
                "bare 15..16 \"b\"",
                "[ 19..20",
                "] 20..21",
                "pair 23..26",
                "bare 23..24 \"c\"",
                "bare 25..26 \"d\"",
                "boolean 29..33",
                "comment 34..37",
                "} 39..40",
                "] 42..43",
            ],
        ),
        // A comment takes tabs and other scripts, and its end is not a newline.
        ("#\té #\r\n", &["comment 0..6"]),
        // Comments before and after the comma, and before the first item.
        (
            "a = [#b\n1#c\n,#d\n]",
            &[
                "pair 0..1",
                "bare 0..1 \"a\"",
                "[ 4..5",
                "comment 5..7",
                "integer 8..9",
                "comment 9..11",
                "comment 13..15",
                "] 16..17",
            ],
        ),
        // A key in digits is a name, and a float in form is two names.
        (
            "3.14 = 1",
            &[
                "pair 0..4",
                "bare 0..1 \"3\"",
                "bare 2..4 \"14\"",
                "integer 7..8",
            ],
        ),
        (
            "'' = '' \n",
            &["pair 0..2", "literal 0..2 \"\"", "literal-string 5..7 \"\""],
        ),
    ];
    for (input, expected) in cases {
        let events: Vec<_> = accepted(input).iter().map(show).collect();
        assert_eq!(events, *expected, "in {input:?}");
    }
}

/// Each kind of scalar with some of its spellings.
const SCALARS: &[(&str, &[&str])] = &[
    ("basic-string", &[r#""""#, r#""a""#]),
    (
        "long-basic-string",
        &[r#""""""""#, "\"\"\"a\nb\"\"\"", r#"""""a"""""#],
    ),
    ("literal-string", &["''", "'a'"]),
    (
        "long-literal-string",
        &["''''''", "'''a\r\nb'''", "''''a'''''"],
    ),
    (
        "integer",
        &[
            "0",
            "+0",
            "-0",
            "7",
            "+99",
            "-17",
            "1_000",
            "1_2_3",
            "0xDEAD_beef",
            "0x00",
            "0o0_7",
            "0b0101",
            "2024",
            "12345",
        ],
    ),
    (
        "float",
        &[
            "0.0",
            "-0.0",
            "+1.0",
            "3.1415",
            "5e+22",
            "1e06",
            "-2E-2",
            "6.626e-34",
            "0e0",
            "1_0.0_1e1_0",
            "inf",
            "+inf",
            "-inf",
            "nan",
            "+nan",
            "-nan",
        ],
    ),
    ("boolean", &["true", "false"]),
    (
        "offset-date-time",
        &[
            "1987-07-05T17:45:00Z",
            "1987-07-05t17:45:56.123456789012z",
            "1987-07-05 17:45Z",
            "1987-07-05 17:45-23:59",
            "2000-02-29T00:00:60+00:00",
        ],
    ),
    (
        "local-date-time",
        &[
            "1987-07-05T17:45:00",
            "1987-07-05 17:45",
            "0000-01-01T23:59:59.5",
        ],
    ),
    (
        "local-date",
        &[
            "1987-07-05",
            "0000-02-29",
            "2020-02-29",
            "2024-02-29",
            "2023-12-31",
            "0999-04-30",
        ],
    ),
    (
        "local-time",
        &["17:45:00", "00:00", "23:59:60.000", "09:08"],
    ),
];

/// Every kind of scalar in every spelling, alone on its line. The range is the
/// source without the blank space around it.
#[test]
fn each_scalar_has_its_kind() {
    for (kind, sources) in SCALARS {
        for source in *sources {
            let end = 6 + source.len();
            for after in ["", " ", "\n", "\r\n", "#", "\t# c"] {
                let input = format!("v =\t  {source}{after}");
                let events = accepted(&input);
                let shown = show(&events[2]);
                let expected = format!("{kind} 6..{end}");
                assert!(
                    shown == expected || shown.starts_with(&format!("{expected} \"")),
                    "{shown} in {input:?}"
                );
            }
        }
    }
}

/// The decoded text of each string form.
#[test]
fn strings_decode_as_their_form_states() {
    let cases: &[(&str, &str)] = &[
        (
            r#""\b\t\n\f\r\e\"\\\x41\u00E9\U0001f408""#,
            "\u{8}\t\n\u{c}\r\u{1b}\"\\A\u{e9}\u{1f408}",
        ),
        (
            r#""\x00\xff\ud7ff\uE000\U0010FFFF""#,
            "\0\u{ff}\u{d7ff}\u{e000}\u{10ffff}",
        ),
        ("\"tab\t'é\u{80}\"", "tab\t'é\u{80}"),
        (r"'C:\new\x'", r"C:\new\x"),
        ("'\t\"'", "\t\""),
        // The first newline goes, and every other one stays as it is.
        ("\"\"\"\n\na\r\nb\"\"\"", "\na\r\nb"),
        ("\"\"\"\r\na\n\"\"\"", "a\n"),
        ("'''\n\na\r\n\\'''", "\na\r\n\\"),
        ("'''\r\n'''", ""),
        // An escaped newline takes all blank space after it.
        ("\"\"\"a\\\n\r\n \t b\"\"\"", "ab"),
        ("\"\"\"a \\ \t\r\n\"\"\"", "a "),
        ("\"\"\"\\\n  \\\n a\\n\\\n\"\"\"", "a\n"),
        // One or two quotes stand anywhere, also beside the delimiters.
        ("\"\"\"\"a\"\"b\"\"\"\"\"", "\"a\"\"b\"\""),
        ("\"\"\"\"\"\"\"\"", "\"\""),
        ("\"\"\"\\\"\"\"\\\"\"\"\"", "\"\"\"\""),
        ("''''a''b'''''", "'a''b''"),
        ("'''''''", "'"),
    ];
    for (source, expected) in cases {
        let input = format!("v = {source}");
        let events = accepted(&input);
        assert_eq!(events[2].text.as_deref(), Some(*expected), "in {input:?}");
        // A quoted key on one line follows the same rules.
        if !source.starts_with("\"\"\"") && !source.starts_with("'''") {
            let input = format!("{source} = 1");
            let events = accepted(&input);
            assert_eq!(events[1].text.as_deref(), Some(*expected), "in {input:?}");
        }
    }
}

/// An input, the names of the events before the error, and the error.
const STEPS: &[(&str, &[&str], Kind, usize)] = &[
    ("[a]x", &["table", "bare", "header-end"], Kind::Syntax, 3),
    (
        "[a]\n[a x]",
        &["table", "bare", "header-end"],
        Kind::Syntax,
        7,
    ),
    (
        "a = [1, @]",
        &["pair", "bare", "[", "integer"],
        Kind::Syntax,
        8,
    ),
    (
        "a = 99999999999999999999x",
        &["pair", "bare"],
        Kind::Syntax,
        24,
    ),
    (
        "a = 99999999999999999999",
        &["pair", "bare"],
        Kind::Range,
        4,
    ),
    (
        "a = 99999999999999999999,",
        &["pair", "bare"],
        Kind::Syntax,
        24,
    ),
    (
        "a = [99999999999999999999",
        &["pair", "bare", "["],
        Kind::Range,
        5,
    ),
    (
        "a = \"b\"c",
        &["pair", "bare", "basic-string"],
        Kind::Syntax,
        7,
    ),
    (
        "a = 1979-05-27 x",
        &["pair", "bare", "local-date"],
        Kind::Syntax,
        15,
    ),
    (
        "a = {b=1, b=2}",
        &["pair", "bare", "{", "pair", "bare", "integer"],
        Kind::Conflict,
        10,
    ),
    // A space that continues a date belongs to its step.
    ("a = 1979-05-27 3", &["pair", "bare"], Kind::Syntax, 15),
    // A carriage return is for the next step, and so is the end of input.
    ("a = 1\rb", &["pair", "bare", "integer"], Kind::Syntax, 6),
    ("# a\rb", &["comment"], Kind::Syntax, 4),
    ("# a\u{1}", &[], Kind::Syntax, 3),
    ("a = [1", &["pair", "bare", "[", "integer"], Kind::Syntax, 6),
    ("a = [1}", &["pair", "bare", "["], Kind::Syntax, 6),
    (
        "a = [''}",
        &["pair", "bare", "[", "literal-string"],
        Kind::Syntax,
        7,
    ),
    ("a.b.c d", &[], Kind::Syntax, 6),
];

/// The caller sees every event of the steps before the one that fails, and none
/// of its own.
#[test]
fn events_before_an_error_are_those_of_earlier_steps() {
    for &(input, expected, kind, offset) in STEPS {
        let (events, found) = read(input.as_bytes(), READ);
        let names: Vec<_> = events
            .iter()
            .map(|event| show(event).split(' ').next().unwrap_or("").to_owned())
            .collect();
        assert_eq!(names, expected, "in {input:?}");
        let before = input.get(..offset).expect("the offset is a boundary");
        let newline = before.rfind('\n').map_or(0, |at| at + 1);
        let line = 1 + usize::from(newline > 0);
        let expected = error(kind, offset, line, offset - newline + 1);
        assert_eq!(found, Some(expected), "in {input:?}");
    }
}

/// Decoded text borrows from the input when no escape changes it.
#[test]
fn text_without_an_escape_is_borrowed() {
    let input = "\"a\" = \"\"\"\nb\n\"\"\"\n'c' = \"\\t\"";
    let borrowed: Vec<_> = accepted(input)
        .iter()
        .filter(|located| !matches!(located.event, Event::KeyValue))
        .map(|located| matches!(located.text, Some(std::borrow::Cow::Borrowed(_))))
        .collect();
    assert_eq!(borrowed, [true, true, true, false]);
}
