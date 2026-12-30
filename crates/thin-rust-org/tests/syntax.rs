// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The accepted forms, the refusals and the limits. The README names the rule behind
//! each expected result.

#![forbid(unsafe_code)]
#![expect(
    clippy::panic,
    clippy::string_slice,
    reason = "a refused source or a range outside the source fails the test"
)]

use core::ops::Range;

use thin_rust_byte_search as _;
use thin_rust_error as _;
use thin_rust_org::{
    Checkbox, Event, EventKind, Limits, OrgError, PlanningKeyword, Priority, parse,
};
use thin_rust_regex as _;
use thin_rust_testkit::prop::text::fragments;
use thin_rust_testkit::prop_test;

const WORDS: [&str; 2] = ["TODO", "DONE"];
const LIMITS: Limits = Limits {
    source_bytes: 4096,
    occurrences: 1000,
    heading_level: 64,
    task_words: 256,
    task_word_bytes: 128,
};

fn read(source: &str) -> Vec<Event> {
    let events = parse(source, &WORDS, LIMITS);
    let events = events.unwrap_or_else(|error| panic!("{source:?}: {error}"));
    assert_replay(source, &events);
    events
}

/// INVARIANT: the events cover each byte once, in order, and every range that they name
/// is a slice of the source.
fn assert_replay(source: &str, events: &[Event]) {
    let mut end = 0;
    for event in events {
        assert_eq!(event.range.start, end, "{source:?}");
        assert!(event.range.end > end, "{source:?}");
        end = event.range.end;
        form(source, event);
    }
    assert_eq!(end, source.len(), "{source:?}");
}

/// The events that are not text, each with the parts of the source that it names.
fn forms(source: &str) -> Vec<String> {
    let events = read(source);
    let events = events.iter().filter(|event| event.kind != EventKind::Text);
    events.map(|event| form(source, event)).collect()
}

fn form(source: &str, event: &Event) -> String {
    let part = |range: &Range<usize>| &source[range.clone()];
    let optional = |range: &Option<Range<usize>>| range.as_ref().map_or("-", part);
    let text = part(&event.range);
    match &event.kind {
        EventKind::Heading {
            level,
            title,
            parent,
        } => format!("heading {level} [{}] {parent:?}", part(title)),
        EventKind::TaskWord { index } => format!("task {index} {text}"),
        EventKind::PriorityCookie(priority) => format!("{priority:?}"),
        EventKind::Tag { name } => format!("tag {text} [{}]", part(name)),
        EventKind::Planning(keyword) => format!("{keyword:?} {text}"),
        EventKind::Directive { name, value } => {
            format!("directive [{}] [{}]", part(name), part(value))
        }
        EventKind::Property { name, value } => {
            format!("property [{}] [{}]", part(name), part(value))
        }
        EventKind::Drawer { name } => format!("drawer [{}]", part(name)),
        EventKind::BlockBegin { name, arguments } => {
            format!("block [{}] [{}]", part(name), part(arguments))
        }
        EventKind::DynamicBlockBegin { arguments } => format!("dynamic [{}]", part(arguments)),
        EventKind::BlockBody => format!("body {text:?}"),
        EventKind::TableEl => format!("table.el {text:?}"),
        EventKind::ListItem { numbered } => format!("item {numbered} {text}"),
        EventKind::ListCounter { value } => format!("counter [{}]", part(value)),
        EventKind::Checkbox(state) => format!("{state:?} {text}"),
        EventKind::Link { path, description } => {
            format!("link [{}] [{}]", part(path), optional(description))
        }
        EventKind::AttachmentLink { path, description } => {
            format!("attachment [{}] [{}]", part(path), optional(description))
        }
        EventKind::Citation { style, content } => {
            format!("citation [{}] [{}]", optional(style), part(content))
        }
        EventKind::Timestamp {
            active,
            time,
            repeater,
        } => format!(
            "timestamp {active} [{}] [{}]",
            optional(time),
            optional(repeater)
        ),
        other => format!("{other:?}"),
    }
}

/// Parts of every form, in an order that a shrinking failure prefers.
const FRAGMENTS: &[&str] = &[
    "\n",
    " ",
    "\t",
    "\r\n",
    "\r",
    "é",
    "* ",
    "*",
    "TODO",
    "[#A]",
    ":a::é:",
    "DEADLINE:",
    "#",
    "# ",
    "#+",
    "name:",
    "#+begin_src",
    "#+END_SRC",
    "#+begin:",
    "#+end:",
    ":PROPERTIES:",
    ":LOGBOOK:",
    ":END:",
    ":ID: x",
    ":-_:",
    "|",
    "|-",
    "+--+",
    "+",
    "-",
    "1.",
    "[@3]",
    "[ ]",
    "[X]",
    "[[",
    "][",
    "]]",
    "attachment:",
    "[cite:",
    "]",
    "<2024-01-01",
    " 09:00",
    ">",
    "\u{feff}",
];

prop_test! {
    /// INVARIANT: every accepted source replays from its events.
    #[test]
    fn events_replay_the_source(source in fragments(FRAGMENTS, 0..24)) {
        if let Ok(events) = parse(&source, &WORDS, LIMITS) {
            assert_replay(&source, &events);
        }
    }
}

#[test]
fn a_byte_order_mark_and_every_line_ending_leave_the_forms_as_they_are() {
    assert_eq!(
        forms("\u{feff}* a\r\n* b\r* c\n* d"),
        [
            "ByteOrderMark",
            "heading 1 [a] None",
            "heading 1 [b] None",
            "heading 1 [c] None",
            "heading 1 [d] None",
        ]
    );
    assert_eq!(read(""), []);
}

#[test]
fn a_heading_has_its_parts_in_order_and_the_nearest_open_parent() {
    assert_eq!(
        forms("* TODO [#b] COMMENT Title  :a::b:\n*** DONE\n** [#Z]x [#A]\n"),
        [
            "heading 1 [COMMENT Title] None",
            "task 0 TODO",
            "Letter('b')",
            "tag :a [a]",
            "tag : []",
            "tag :b: [b]",
            "heading 3 [] Some(0)",
            "task 1 DONE",
            "heading 2 [x [#A]] Some(0)",
            "Letter('Z')",
        ]
    );
}

#[test]
fn words_that_miss_a_rule_of_the_heading_stay_in_its_title() {
    for title in [
        "TODO\tx", "TODOx", "[#AB]", "x :a", "x ::", "x :a-b:", "x :²:",
    ] {
        assert_eq!(
            forms(&format!("* {title}\n")),
            [format!("heading 1 [{title}] None")]
        );
    }
    // A combining mark, a letter number and a decimal digit are tag characters.
    assert_eq!(
        forms("* x :e\u{301}Ⅷ٣_@#%:")[1],
        "tag :e\u{301}Ⅷ٣_@#%: [e\u{301}Ⅷ٣_@#%]"
    );
    // The stars stand at the margin, and a space follows them.
    assert_eq!(forms("*\n*\tx\n**x\n"), [""; 0]);
}

/// The numbers go from 0 to 64 and have no leading zero.
#[test]
fn a_priority_number_outside_its_range_stays_in_the_title() {
    for (number, priority) in [
        ("0", Some(0)),
        ("64", Some(64)),
        ("65", None),
        ("100", None),
        ("01", None),
    ] {
        let events = read(&format!("* [#{number}]"));
        let kind = events.last().map(|event| &event.kind);
        let expected = priority.map_or(EventKind::Text, |number| {
            EventKind::PriorityCookie(Priority::Number(number))
        });
        assert_eq!(kind, Some(&expected), "{number}");
    }
}

#[test]
fn a_planning_keyword_starts_the_line_after_a_heading_alone() {
    for (spelling, keyword) in [
        ("DEADLINE:", PlanningKeyword::Deadline),
        ("scheduled:", PlanningKeyword::Scheduled),
        ("Closed:", PlanningKeyword::Closed),
    ] {
        assert_eq!(
            forms(&format!("* a\n{spelling}<2024-01-01>\n{spelling}\n")),
            [
                "heading 1 [a] None",
                &format!("{keyword:?} {spelling}"),
                "timestamp true [-] [-]",
            ]
        );
    }
}

#[test]
fn a_property_drawer_stands_after_a_heading_or_at_the_start_of_the_document() {
    let drawer = ":PROPERTIES:\n:ID: a b\n:x:y:\n:END:\n";
    for before in ["", "# comment\n", "* a\n", "* a\nCLOSED:\n"] {
        let found = forms(&format!("{before}{drawer}"));
        assert_eq!(
            found[found.len() - 4..],
            [
                "PropertyDrawer",
                "property [ID] [a b]",
                "property [x:y] []",
                "DrawerEnd",
            ],
            "{before:?}"
        );
    }
    // A hash and a tab are no comment, also where nothing follows them.
    for before in [
        "\n",
        "text\n",
        "#\t\n",
        "#\tx\n",
        "* a\n# comment\n",
        "* a\n\n",
    ] {
        let found = forms(&format!("{before}{drawer}"));
        assert_eq!(
            found[found.len() - 2..],
            ["drawer [PROPERTIES]", "DrawerEnd"],
            "{before:?}"
        );
    }
    // One line that is no property line makes the whole drawer generic, so its names
    // are not property names.
    for line in [":ID:x", ":ID:\tx", "text", ""] {
        assert_eq!(
            forms(&format!(":PROPERTIES:\n:é: x\n{line}\n:END:\n")),
            ["drawer [PROPERTIES]", "DrawerEnd"]
        );
    }
}

#[test]
fn a_drawer_or_a_block_needs_its_last_line_before_the_next_heading() {
    assert_eq!(
        forms(":LOGBOOK:\n- a\n:END:\n:-_:\n:END:\n:END:\n"),
        [
            "drawer [LOGBOOK]",
            "item false -",
            "DrawerEnd",
            "drawer [-_]",
            "DrawerEnd",
        ]
    );
    // The end line has any letter case, and it is text where it stands alone.
    assert_eq!(
        forms(
            ":LOGBOOK:\n:end:\n:-:\n:eNd:\n* a\n:PROPERTIES:\n:ID: x\n:End:\n:end:\n* b\n:END:\n"
        ),
        [
            "drawer [LOGBOOK]",
            "DrawerEnd",
            "drawer [-]",
            "DrawerEnd",
            "heading 1 [a] None",
            "PropertyDrawer",
            "property [ID] [x]",
            "DrawerEnd",
            "heading 1 [b] None",
        ]
    );
    assert_eq!(
        forms(":LOGBOOK:\n#+begin_src\n#+begin: x\n* a\n:END:\n#+end_src\n"),
        ["heading 1 [a] None"]
    );
    // The last line of the drawer comes before the last line of the block.
    assert_eq!(
        forms(":LOGBOOK:\n#+begin_src\n:END:\n#+end_src\n"),
        ["drawer [LOGBOOK]", "DrawerEnd"]
    );
}

#[test]
fn a_block_is_opaque_and_its_name_matches_in_any_letter_case() {
    assert_eq!(
        forms("#+BEGIN_src beta gamma\n- [x] [[a]]\n:END:\n#+end_b\n#+End_SRC\n[[c]]"),
        [
            "block [src] [beta gamma]",
            "body \"- [x] [[a]]\\n:END:\\n#+end_b\\n\"",
            "BlockEnd",
            "link [c] [-]",
        ]
    );
    assert_eq!(
        forms("#+begin: alpha :x 1\n| a\n#+END:\n#+begin_COMMENT\n#+end_comment"),
        [
            "dynamic [alpha :x 1]",
            "body \"| a\\n\"",
            "BlockEnd",
            "block [COMMENT] []",
            "BlockEnd",
        ]
    );
    assert_eq!(
        forms("#+begin_src\na\n#+END_SRC\n#+BEGIN_SRC\nb\n#+end_src\n"),
        [
            "block [src] []",
            "body \"a\\n\"",
            "BlockEnd",
            "block [SRC] []",
            "body \"b\\n\"",
            "BlockEnd",
        ]
    );
}

#[test]
fn a_hash_starts_a_directive_or_a_comment() {
    assert_eq!(
        forms("#+TITLE: a [[b]]\n#+call:x\n# c [[d]]\n#\n#x\n#+a b:\n#+:\n"),
        [
            "directive [TITLE] [a [[b]]]",
            "directive [call] [x]",
            "Comment",
            "Comment",
        ]
    );
}

#[test]
fn tables_have_rows_rules_and_closed_borders() {
    assert_eq!(
        forms(" | a | [[b]] |\n|-+-|\n+--+-+\n| a|b|\n+--+-+\n|c\ntext\n+--+\n"),
        [
            "TableRow",
            "link [b] [-]",
            "TableRule",
            "table.el \"+--+-+\\n| a|b|\\n+--+-+\\n\"",
            "TableRow",
        ]
    );
}

#[test]
fn a_list_item_has_a_marker_a_counter_and_a_checkbox() {
    assert_eq!(
        forms("- a\n+ b\n * c\n1. d\n12) e\n-\n-f\n1.5\na. g\n"),
        [
            "item false -",
            "item false +",
            "item false *",
            "item true 1.",
            "item true 12)",
            "item false -",
        ]
    );
    let state = |state: Checkbox| format!("{state:?}");
    assert_eq!(
        forms("1. [@3] [X] a\n- [@a] [-]\n- [@start:3]\n- [ ]\n[X]\n- [@b]\n"),
        [
            "item true 1.",
            "counter [3]",
            &(state(Checkbox::Checked) + " [X]"),
            "item false -",
            "counter [a]",
            &(state(Checkbox::Partial) + " [-]"),
            "item false -",
            "counter [3]",
            "item false -",
            &(state(Checkbox::Unchecked) + " [ ]"),
            "item false -",
            "counter [b]",
        ]
    );
    // One digit, leading zeros and more digits than a `u128` holds stay as written.
    for digits in [
        "1",
        "20",
        "007",
        "0000340282366920938463463374607431768211456",
    ] {
        let source = format!("- [@{digits}]");
        let counter = read(&source).pop().map(|event| (event.range, event.kind));
        let value = 4..4 + digits.len();
        let expected = (2..source.len(), EventKind::ListCounter { value });
        assert_eq!(counter, Some(expected), "{digits}");
    }
}

#[test]
fn links_and_citations_are_read_after_an_unclosed_bracket() {
    assert_eq!(
        forms("[[a [[b]] [[c][d]e]] [[attachment:f][g]] [[]] [[h][]] [[i"),
        ["link [b] [-]", "link [c] [d]e]", "attachment [f] [g]",]
    );
    assert_eq!(
        forms("[cite:@a] [cite/nil:@b] [cite/noauthor/bare:@c] [cite/x] [[d]] [cite:@e"),
        [
            "citation [-] [@a]",
            "citation [nil] [@b]",
            "citation [noauthor/bare] [@c]",
            "link [d] [-]",
        ]
    );
    // The closing bracket is on the line of the opening one, or there is no citation.
    for source in ["[cite:@a\n]", "[cite/nil:@a\r\n]", "[cite/x:@a"] {
        assert_eq!(forms(source), [""; 0], "{source:?}");
    }
    // The first closing mark ends a citation, also after another opening bracket. The
    // path of a link has no brackets, so the first opener here is text.
    let ranges = |source| {
        let events = read(source).into_iter();
        events
            .map(|event| (event.range, event.kind))
            .collect::<Vec<_>>()
    };
    let citation = EventKind::Citation {
        style: None,
        content: 6..12,
    };
    assert_eq!(
        ranges("[cite:@a [[b]]"),
        [(0..13, citation), (13..14, EventKind::Text)]
    );
    let link = EventKind::Link {
        path: 6..7,
        description: None,
    };
    assert_eq!(ranges("[[a [[b]]"), [(0..4, EventKind::Text), (4..9, link)]);
}

#[test]
fn a_timestamp_has_an_optional_day_time_span_and_repeater() {
    for (inside, parts) in [
        ("2024-01-01", "[-] [-]"),
        ("2024-01-01 Xyz", "[-] [-]"),
        ("2024-01-01 Mon 09:00", "[09:00] [-]"),
        ("2024-01-01 Mon 09:00-10:00", "[09:00-10:00] [-]"),
        ("2024-01-01 09:00", "[09:00] [-]"),
        ("2024-01-01 Mon +1w", "[-] [+1w]"),
        ("2024-99-99 Mon 09:00-10:00 +12h", "[09:00-10:00] [+12h]"),
    ] {
        let active = forms(&format!("<{inside}>"));
        assert_eq!(active, [format!("timestamp true {parts}")]);
        let inactive = forms(&format!("[{inside}]"));
        assert_eq!(inactive, [format!("timestamp false {parts}")]);
    }
    assert_eq!(
        forms("<2024-01-01>--<2024-01-02>"),
        ["timestamp true [-] [-]"; 2]
    );
    // The first bracket has no closing one.
    assert_eq!(
        forms("<2024-01-01 9 [2024-01-01]"),
        ["timestamp false [-] [-]"]
    );
}

#[test]
fn an_undecided_spelling_is_refused_at_its_offset() {
    for (source, offset) in [
        ("a <2024-01-01 Mon ++1w>", 18),
        ("a <2024-01-01 Mon .+1w>", 18),
        ("a <2024-01-01 Mon -5d>", 18),
        ("a <2024-01-01 +1w +1w>", 18),
        ("a <2024-01-01 +1x>", 14),
        ("a <2024-01-01 9:00>", 14),
        ("a <2024-01-01 09:00-9:00>", 19),
        ("a <2024-01-01 09:00-10:00-11:00>", 25),
        ("a [2024-01-01 09:00 10:00]", 20),
        ("a <2024-01-01 Mé>", 14),
        ("a <2024-01-01Mon>", 13),
        ("a <2024-01-01 >", 13),
        ("a [cite/text:@b]", 8),
        ("- [x] a", 2),
        ("- [@A] a", 2),
        ("- [@start:a] a", 2),
        ("- [@c] a", 2),
        ("- [@3x] a", 2),
        ("- [@] a", 2),
        ("- [@start:4] a", 2),
        // The first closing mark ends the date, so the second bracket is in it.
        ("[2024-01-01 [[b]]", 12),
        ("<2024-01-01 <2024-01-02>", 12),
    ] {
        let refused = parse(source, &WORDS, LIMITS);
        let expected = Err(OrgError::UndecidedSpelling { offset });
        assert_eq!(refused, expected, "{source}");
    }
}

#[test]
fn an_undecided_name_is_refused_only_where_the_form_is_complete() {
    for name in [
        "properties",
        "Logbook",
        "NOTES",
        "_-é",
        "_-\u{1}",
        "END",
        "end",
    ] {
        assert_eq!(
            parse(&format!("a\n:{name}:\n:END:\n"), &WORDS, LIMITS),
            Err(OrgError::UndecidedDrawerName { offset: 3 }),
            "{name:?}"
        );
        // Without a last line there is no drawer.
        assert_eq!(
            forms(&format!("a\n:{name}:\n* b\n:END:\n")),
            ["heading 1 [b] None"]
        );
    }
    for name in ["a", "quote", "src-a_b.1", "aé", "src\u{1}"] {
        assert_eq!(
            parse(&format!("#+begin_{name}\n#+end_{name}\n"), &WORDS, LIMITS),
            Err(OrgError::UndecidedBlockName { offset: 8 })
        );
    }
    for name in ["é", "a\u{b}b", "a\u{1}"] {
        assert_eq!(
            parse(&format!("#+{name}: x"), &WORDS, LIMITS),
            Err(OrgError::UndecidedDirectiveName { offset: 2 }),
            "{name:?}"
        );
        // Without a colon there is no directive.
        assert_eq!(forms(&format!("#+{name} x")), [""; 0]);
        assert_eq!(
            parse(
                &format!(":PROPERTIES:\n:{name}: c\n:END:\n"),
                &WORDS,
                LIMITS
            ),
            Err(OrgError::UndecidedPropertyName { offset: 14 }),
            "{name:?}"
        );
    }
}

/// The source has 10 bytes, 3 events and level 2.
#[test]
fn each_limit_accepts_its_value_and_refuses_the_next() {
    let source = "** TODO a\n";
    let exact = Limits {
        source_bytes: 10,
        occurrences: 3,
        heading_level: 2,
        task_words: 2,
        task_word_bytes: 4,
    };
    let accepted = parse(source, &WORDS, exact).expect("each limit has its value");
    assert_replay(source, &accepted);
    assert_eq!(accepted.len(), 3);

    let refused = |source, words: &[&str], limits| {
        parse(source, words, limits).map_err(|error| (error, error.offset()))
    };
    let error = OrgError::SourceTooLong {
        length: 11,
        limit: 10,
        offset: 10,
    };
    assert_eq!(refused("** TODO ab\n", &WORDS, exact), Err((error, 10)));
    let longer = Limits {
        source_bytes: 11,
        ..exact
    };
    let error = OrgError::TooManyOccurrences {
        limit: 3,
        offset: 10,
    };
    assert_eq!(refused("** TODO a\n\n", &WORDS, longer), Err((error, 10)));
    let error = OrgError::HeadingTooDeep {
        level: 3,
        limit: 2,
        offset: 2,
    };
    assert_eq!(refused("a\n*** b\n", &WORDS, exact), Err((error, 2)));
    let error = OrgError::TooManyTaskWords {
        count: 3,
        limit: 2,
        offset: 2,
    };
    let words = ["TODO", "DONE", "WAIT"];
    assert_eq!(refused(source, &words, exact), Err((error, 2)));
    let error = OrgError::TaskWordTooLong {
        length: 5,
        limit: 4,
        offset: 1,
    };
    assert_eq!(refused(source, &["TODO", "LATER"], exact), Err((error, 1)));
    let error = OrgError::EmptyTaskWord { offset: 1 };
    assert_eq!(refused(source, &["TODO", ""], exact), Err((error, 1)));
    // The text before a form comes before the refusal of the form, and the refusal comes
    // before the limit that the form itself would pass.
    let many = |limit, offset| OrgError::TooManyOccurrences { limit, offset };
    let deep = OrgError::HeadingTooDeep {
        level: 65,
        limit: 64,
        offset: 0,
    };
    let undecided = OrgError::UndecidedSpelling { offset: 14 };
    let stars = "*".repeat(65) + " a";
    for (source, occurrences, error) in [
        ("a <2024-01-01 9:00>", 0, many(0, 0)),
        ("a <2024-01-01 9:00>", 1, undecided),
        ("-  [x]", 1, many(1, 1)),
        (&stars, 0, deep),
    ] {
        let few = Limits {
            occurrences,
            ..LIMITS
        };
        assert_eq!(
            refused(source, &WORDS, few),
            Err((error, error.offset())),
            "{source}"
        );
    }
}
