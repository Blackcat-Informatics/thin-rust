// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Each recognized form, with the events that the profile and the choices of the
//! README give for it. Every case also checks that the events cover the source
//! once, in order.

#![forbid(unsafe_code)]
#![expect(
    clippy::string_slice,
    clippy::expect_used,
    reason = "a range or a source that the reader gets wrong fails the test"
)]

use thin_rust_org::{Checkbox, Event, EventKind, Limits, OrgError, Planning, parse};

const WIDE: Limits = Limits {
    length: 4096,
    occurrences: 512,
    level: 16,
    task_words: 8,
    task_word_length: 16,
};

/// The form of one event with the source of each of its details.
fn label(source: &str, events: &[Event], event: &Event) -> String {
    let at = |range: &std::ops::Range<usize>| &source[range.clone()];
    match &event.kind {
        EventKind::ByteOrderMark => "bom".into(),
        EventKind::Heading {
            level,
            parent,
            title,
        } => {
            let parent = parent.map(|index| &source[events[index].range.clone()]);
            format!("h{level} under={parent:?} title={}", at(title))
        }
        EventKind::TaskWord { word } => format!("task {}", at(word)),
        EventKind::Priority { value } => format!("priority {}", at(value)),
        EventKind::Tag { name } => format!("tag {}", at(name)),
        EventKind::Planning { keyword } => match keyword {
            Planning::Closed => "closed".into(),
            Planning::Deadline => "deadline".into(),
            Planning::Scheduled => "scheduled".into(),
            _ => "planning".into(),
        },
        EventKind::Directive { name, value } => {
            format!("directive {}={}", at(name), at(value))
        }
        EventKind::Comment { text } => format!("comment {}", at(text)),
        EventKind::DrawerStart { name } => format!("drawer {}", at(name)),
        EventKind::PropertyDrawerStart { name } => format!("properties {}", at(name)),
        EventKind::Property { name, value } => {
            format!("property {}={}", at(name), at(value))
        }
        EventKind::DrawerEnd => "/drawer".into(),
        EventKind::DynamicBlockStart { parameters } => format!("dynamic {}", at(parameters)),
        EventKind::DynamicBlockEnd => "/dynamic".into(),
        EventKind::BlockStart { name, parameters } => {
            format!("block {} {}", at(name), at(parameters))
        }
        EventKind::BlockLine => "body".into(),
        EventKind::BlockEnd => "/block".into(),
        EventKind::TableRow => "row".into(),
        EventKind::TableElLine => "table.el".into(),
        EventKind::ListItem { bullet } => format!("item {}", at(bullet)),
        EventKind::Counter { value } => format!("counter {}", at(value)),
        EventKind::Checkbox { state } => match state {
            Checkbox::Empty => "box empty".into(),
            Checkbox::Partial => "box partial".into(),
            Checkbox::Checked => "box checked".into(),
            _ => "box".into(),
        },
        EventKind::Text => "text".into(),
        EventKind::Link {
            path,
            description,
            attachment,
        } => {
            let form = if *attachment { "attachment" } else { "link" };
            format!("{form} {} {:?}", at(path), description.as_ref().map(at))
        }
        EventKind::Citation => "citation".into(),
        EventKind::Timestamp { active, repeater } => format!(
            "{} {:?}",
            if *active { "active" } else { "inactive" },
            repeater.as_ref().map(at)
        ),
        _ => "unknown".into(),
    }
}

/// Reads a source, checks that the events cover it and gives each event with the
/// bytes that it covers.
fn read(source: &str) -> Vec<(String, &str)> {
    let events = parse(source, &["TODO", "DONE"], WIDE).expect("source within the limits");
    let mut end = 0;
    for event in &events {
        assert_eq!(event.range.start, end, "a gap or an overlap in {source:?}");
        assert!(event.range.end > end, "an empty event in {source:?}");
        end = event.range.end;
    }
    assert_eq!(end, source.len(), "bytes left over in {source:?}");
    events
        .iter()
        .map(|event| (label(source, &events, event), &source[event.range.clone()]))
        .collect()
}

#[track_caller]
fn check(source: &str, expected: &[(&str, &str)]) {
    let found = read(source);
    let found: Vec<(&str, &str)> = found
        .iter()
        .map(|(label, covered)| (label.as_str(), *covered))
        .collect();
    assert_eq!(found, expected, "{source:?}");
}

/// The forms alone, without the text events.
fn forms(source: &str) -> Vec<String> {
    read(source)
        .into_iter()
        .map(|(label, _)| label)
        .filter(|label| label != "text")
        .collect()
}

#[test]
fn empty_input_mixed_endings_and_a_byte_order_mark_are_covered() {
    check("", &[]);
    check(
        "a\nb\r\nc\rd",
        &[
            ("text", "a\n"),
            ("text", "b\r\n"),
            ("text", "c\r"),
            ("text", "d"),
        ],
    );
    check(
        "\u{feff}* a\r\n",
        &[
            ("bom", "\u{feff}"),
            ("h1 under=None title=a", "* "),
            ("text", "a\r\n"),
        ],
    );
    check("\u{feff}", &[("bom", "\u{feff}")]);
    // Only the first mark is ignored.
    check(
        "x\n\u{feff}* a",
        &[("text", "x\n"), ("text", "\u{feff}* a")],
    );
}

#[test]
fn a_heading_is_unindented_stars_and_a_space() {
    check(
        "* a\n** b\n*** c\n** d\n* e",
        &[
            ("h1 under=None title=a", "* "),
            ("text", "a\n"),
            ("h2 under=Some(\"* \") title=b", "** "),
            ("text", "b\n"),
            ("h3 under=Some(\"** \") title=c", "*** "),
            ("text", "c\n"),
            ("h2 under=Some(\"* \") title=d", "** "),
            ("text", "d\n"),
            ("h1 under=None title=e", "* "),
            ("text", "e"),
        ],
    );
    check(" * a", &[("item *", " * "), ("text", "a")]);
    check(
        "*a\n**\n*\tb",
        &[("text", "*a\n"), ("text", "**\n"), ("text", "*\tb")],
    );
}

#[test]
fn a_heading_has_a_task_word_a_priority_a_title_and_tags() {
    check(
        "** TODO [#A] Ship it  :a::b:  \n",
        &[
            ("h2 under=None title=Ship it", "** "),
            ("task TODO", "TODO "),
            ("priority A", "[#A] "),
            ("text", "Ship it  "),
            ("tag a", ":a:"),
            ("tag ", ":"),
            ("tag b", "b:"),
            ("text", "  \n"),
        ],
    );
    assert_eq!(forms("* DONE"), ["h1 under=None title=", "task DONE"]);
}

#[test]
fn a_task_word_is_followed_by_a_space_or_the_line_end() {
    assert_eq!(forms("* TODO\tx"), ["h1 under=None title=TODO\tx"]);
    assert_eq!(forms("* TODOx"), ["h1 under=None title=TODOx"]);
    assert_eq!(forms("* todo"), ["h1 under=None title=todo"]);
    assert_eq!(forms("* x TODO"), ["h1 under=None title=x TODO"]);
}

#[test]
fn a_priority_cookie_is_read_in_the_first_position_only() {
    // The source of each case is its two parts around the hash and the value.
    for (before, value, after) in [
        ("* [", "a", "]x"),
        ("* TODO [", "0", "]x"),
        ("* [", "64", "] x"),
        ("* [", "Z", "]"),
    ] {
        let source = format!("{before}#{value}{after}");
        let priority = format!("priority {value}");
        assert!(forms(&source).contains(&priority), "{source}");
    }
    for value in ["65", "05", "AB", ""] {
        let source = format!("* [#{value}] x");
        assert_eq!(forms(&source).len(), 1, "{source}");
    }
    assert_eq!(forms("* x [#A]").len(), 1);
    assert_eq!(forms("* COMMENT x"), ["h1 under=None title=COMMENT x"]);
}

#[test]
fn tags_are_the_last_word_between_two_colons() {
    // A combining mark, a letter number and the four signs belong to a tag.
    assert_eq!(
        forms("* t :e\u{301}\u{2160}7_@#%:"),
        [
            "h1 under=None title=t".to_owned(),
            "tag e\u{301}\u{2160}7_@#%".to_owned()
        ]
    );
    assert_eq!(forms("* :a:"), ["h1 under=None title=", "tag a"]);
    assert_eq!(
        forms("* [#A]:a:"),
        ["h1 under=None title=", "priority A", "tag a"]
    );
    // A superscript digit, an enclosed digit and a hyphen do not.
    for source in [
        "* t :\u{b2}:",
        "* t :\u{2460}:",
        "* t :a-b:",
        "* t :a: x",
        "* t :a",
        "* t a:",
        "* t :",
    ] {
        assert_eq!(forms(source).len(), 1, "{source}");
    }
}

#[test]
fn a_planning_line_stands_directly_after_a_heading() {
    check(
        "* a\n  Deadline:<2026-01-02> x\n",
        &[
            ("h1 under=None title=a", "* "),
            ("text", "a\n"),
            ("deadline", "  Deadline:"),
            ("active None", "<2026-01-02>"),
            ("text", " x\n"),
        ],
    );
    assert_eq!(forms("* a\nSCHEDULED: x")[1], "scheduled");
    assert_eq!(forms("* a\nclosed: x")[1], "closed");
    assert_eq!(forms("* a\n\nCLOSED: x").len(), 1);
    assert_eq!(forms("CLOSED: x"), [""; 0]);
    assert_eq!(forms("* a\nCLOSED x").len(), 1);
}

#[test]
fn a_directive_is_a_name_without_blanks_and_a_colon() {
    check(
        "#+name: tbl \n",
        &[("directive name=tbl", "#+name: tbl \n")],
    );
    check("  #+A:b:c", &[("directive A=b:c", "  #+A:b:c")]);
    for source in ["#+a b: v", "#+a\tb: v", "#+: v", "#+name", "#+end_src"] {
        assert_eq!(forms(source), [""; 0], "{source}");
    }
}

#[test]
fn a_comment_is_a_hash_and_a_space_or_the_line_end() {
    check(
        "# a <2026-01-02>\n  #\n#x\n#\t\n#\tx",
        &[
            ("comment a <2026-01-02>", "# a <2026-01-02>\n"),
            ("comment ", "  #\n"),
            ("text", "#x\n"),
            ("text", "#\t\n"),
            ("text", "#\tx"),
        ],
    );
}

#[test]
fn a_property_drawer_stands_after_a_heading_or_its_planning_line() {
    check(
        "* a\n:PROPERTIES:\n:ID: x y \n:a:b:\n :END:\n",
        &[
            ("h1 under=None title=a", "* "),
            ("text", "a\n"),
            ("properties PROPERTIES", ":PROPERTIES:\n"),
            ("property ID=x y", ":ID: x y \n"),
            ("property a:b=", ":a:b:\n"),
            ("/drawer", " :END:\n"),
        ],
    );
    assert_eq!(
        forms("* a\nCLOSED: x\n:properties:\n:end:")[2],
        "properties properties"
    );
}

#[test]
fn a_property_drawer_stands_at_the_start_of_the_zeroth_section() {
    for source in [
        ":PROPERTIES:\n:ID: d\n:END:",
        "# c\n#\n:PROPERTIES:\n:ID: d\n:END:",
        "\u{feff}:PROPERTIES:\n:ID: d\n:END:",
    ] {
        assert!(
            forms(source).contains(&"property ID=d".to_owned()),
            "{source}"
        );
    }
}

#[test]
fn the_same_lines_elsewhere_form_a_generic_drawer() {
    for source in [
        "\n:PROPERTIES:\n:ID: d\n:END:",
        "x\n:PROPERTIES:\n:ID: d\n:END:",
        "#+a: b\n:PROPERTIES:\n:ID: d\n:END:",
        "#\t \n:PROPERTIES:\n:ID: d\n:END:",
        "* a\n# c\n:PROPERTIES:\n:ID: d\n:END:",
        "* a\n\n:PROPERTIES:\n:ID: d\n:END:",
        // A line that is no property line makes the whole drawer generic.
        ":PROPERTIES:\n:ID: d\nx\n:END:",
        ":PROPERTIES:\n:ID:d\n:END:",
        ":PROPERTIES:\n:ID:\td\n:END:",
        ":PROPERTIES:\n\n:END:",
    ] {
        let found = forms(source);
        assert!(found.contains(&"drawer PROPERTIES".to_owned()), "{source}");
        assert!(found.contains(&"/drawer".to_owned()), "{source}");
        assert!(!found.iter().any(|f| f.starts_with("propert")), "{source}");
    }
}

#[test]
fn a_logbook_and_a_name_of_hyphens_and_underscores_begin_a_drawer() {
    for name in ["LOGBOOK", "logbook", "-", "_-_"] {
        let source = format!(":{name}:\n- a\n:End:");
        assert_eq!(
            forms(&source),
            [
                format!("drawer {name}"),
                "item -".to_owned(),
                "/drawer".to_owned()
            ]
        );
    }
    for source in [":a b:\n:end:", "::\n:end:", ":a: x\n:end:", ": a:\n:end:"] {
        assert_eq!(forms(source), [""; 0], "{source}");
    }
}

fn refused(source: &str) -> Option<OrgError> {
    parse(source, &["TODO"], WIDE).err()
}

/// UNPROVED: whether these lines begin a drawer depends on the held set of word
/// constituents of the Org mode syntax table. The reader refuses them.
#[test]
fn unproved_drawer_names_are_refused() {
    for name in [
        "a", "end", "NOTES", "x1", "a.b", "a:b", "e\u{301}", "\u{b2}", "a\u{a0}b",
    ] {
        let source = format!("x\n:{name}:\n:end:");
        assert_eq!(
            refused(&source),
            Some(OrgError::UndecidedDrawerName { offset: 2 }),
            "{source}"
        );
        // Without an end line the same line is text under any set.
        assert_eq!(forms(&format!("x\n:{name}:")), [""; 0], "{name}");
    }
    // No drawer opens inside a drawer, and a block is not read.
    assert_eq!(refused(":logbook:\n:a:\n:end:"), None);
    assert_eq!(refused("#+begin_q\n:a:\n:end:\n#+end_q"), None);
}

/// UNPROVED: whether these names hold whitespace depends on the held whitespace
/// syntax of Emacs. The reader refuses them.
#[test]
fn unproved_directive_names_are_refused() {
    for name in ["a\u{a0}b", "a\u{c}b", "a\u{b}", "caf\u{e9}", "a\u{3000}"] {
        let source = format!("x\n#+{name}: v");
        assert_eq!(
            refused(&source),
            Some(OrgError::UndecidedDirectiveName { offset: 2 }),
            "{source:?}"
        );
        // Without a colon there is no directive under any set.
        assert_eq!(forms(&format!("#+{name}")), [""; 0], "{name:?}");
    }
}

#[test]
fn a_drawer_or_block_needs_its_end_before_the_next_heading() {
    for source in [
        ":logbook:\n",
        ":logbook:\n* h\n:end:",
        "#+begin_src\n",
        "#+begin_src\n* h\n#+end_src",
        "#+begin_src\n#+end_example",
        "#+begin: x\n* h\n#+end_src",
    ] {
        let found = forms(source);
        assert!(
            found.iter().all(|f| f.starts_with('h')),
            "{source}: {found:?}"
        );
    }
    check(
        "#+begin_a: [[p]]\n",
        &[
            ("text", "#+begin_a: "),
            ("link p None", "[[p]]"),
            ("text", "\n"),
        ],
    );
}

#[test]
fn a_block_is_opaque_and_ends_at_its_own_keyword() {
    check(
        "#+BEGIN_Src rust -n \n[[a]]\n:a:\n#+end_example\n# c\n  #+End_SRC  \nx",
        &[
            ("block Src rust -n", "#+BEGIN_Src rust -n \n"),
            ("body", "[[a]]\n"),
            ("body", ":a:\n"),
            ("body", "#+end_example\n"),
            ("body", "# c\n"),
            ("/block", "  #+End_SRC  \n"),
            ("text", "x"),
        ],
    );
    assert_eq!(
        forms("#+begin_q\n#+end_q x\n#+end_q"),
        ["block q ", "body", "/block"]
    );
    // A block without an end does not hide a later one.
    assert_eq!(
        forms("#+begin_a\n#+begin_b\n#+end_b\n#+begin_a\n#+end_b"),
        ["block b ", "/block"]
    );
    // Two blocks of one name in a section each take the first end line after
    // their own opener, whatever the letter case.
    assert_eq!(
        forms("#+begin_a\n#+end_a\n#+begin_A\nx\n#+END_a\n"),
        ["block a ", "/block", "block A ", "body", "/block"]
    );
}

#[test]
fn inside_a_drawer_a_block_ends_before_the_end_of_the_drawer() {
    assert_eq!(
        forms(":-:\n#+begin_x\n#+end_x\n:end:"),
        ["drawer -", "block x ", "/block", "/drawer"]
    );
    assert_eq!(
        forms(":-:\n#+begin_x\n:end:\n#+end_x"),
        ["drawer -", "/drawer"]
    );
    // Outside a drawer the same end line is opaque.
    assert_eq!(
        forms("#+begin_x\n:end:\n#+end_x"),
        ["block x ", "body", "/block"]
    );
    // A drawer does not open inside a drawer.
    assert_eq!(forms(":-:\n:_:\n:end:\n:end:"), ["drawer -", "/drawer"]);
}

#[test]
fn a_dynamic_block_has_a_begin_and_an_end_line() {
    check(
        "#+BEGIN: clock :x 1\n| a\n#+End:\n",
        &[
            ("dynamic clock :x 1", "#+BEGIN: clock :x 1\n"),
            ("row", "| "),
            ("text", "a\n"),
            ("/dynamic", "#+End:\n"),
        ],
    );
    assert_eq!(forms("#+begin: x\n"), [""; 0]);
    assert_eq!(forms("#+end:"), ["directive end="]);
    assert_eq!(
        forms("#+begin: x\n:-:\n:end:\n#+end:"),
        ["dynamic x", "drawer -", "/drawer", "/dynamic"]
    );
    assert_eq!(
        forms(":-:\n#+begin: x\n:end:\n#+end:"),
        ["drawer -", "/drawer", "directive end="]
    );
    assert_eq!(
        forms("#+begin: x\n:-:\n#+end:\n:end:"),
        ["dynamic x", "/dynamic"]
    );
}

#[test]
fn a_table_row_begins_with_a_bar() {
    check(
        " | a | [[p]] |\n|---+---|",
        &[
            ("row", " | "),
            ("text", "a | "),
            ("link p None", "[[p]]"),
            ("text", " |\n"),
            ("row", "|"),
            ("text", "---+---|"),
        ],
    );
}

#[test]
fn a_table_el_table_runs_from_a_border_line_to_a_border_line() {
    check(
        "+---+--+\n| [[a]] |\n +---+--+ \nx",
        &[
            ("table.el", "+---+--+\n"),
            ("table.el", "| [[a]] |\n"),
            ("table.el", " +---+--+ \n"),
            ("text", "x"),
        ],
    );
    assert_eq!(
        forms("+-+\n| a |\n+-+\n| b |\n+-+\n| c"),
        [
            "table.el", "table.el", "table.el", "table.el", "table.el", "row"
        ]
    );
    // Without a closing border there is no table.el table.
    assert_eq!(forms("+---+\n| a |\n"), ["row"]);
    assert_eq!(forms("+---+\n\n+---+"), [""; 0]);
}

#[test]
fn a_list_item_has_a_bullet_or_a_number() {
    for (source, bullet) in [
        ("- a", "-"),
        ("+ a", "+"),
        ("  * a", "*"),
        ("1. a", "1."),
        ("  12) a", "12)"),
        ("-", "-"),
        ("-\ta", "-"),
    ] {
        assert_eq!(forms(source), [format!("item {bullet}")], "{source}");
    }
    for source in ["-a", "1.a", "a. b", "1 b", "--"] {
        assert_eq!(forms(source), [""; 0], "{source}");
    }
}

#[test]
fn a_counter_may_precede_a_checkbox() {
    check(
        "1. [@3] [X] a\n",
        &[
            ("item 1.", "1. "),
            ("counter 3", "[@3] "),
            ("box checked", "[X] "),
            ("text", "a\n"),
        ],
    );
    assert_eq!(forms("- [@a] x")[1], "counter a");
    assert_eq!(forms("- [@start:3]")[1], "counter 3");
    assert_eq!(forms("- [ ] x")[1], "box empty");
    assert_eq!(forms("- [-]")[1], "box partial");
    assert_eq!(forms("- [x] y")[1], "box checked");
    for source in ["- [@ab] x", "- [@3]x", "- [  ] x", "- [X]x", "- a [X]"] {
        assert_eq!(forms(source), ["item -"], "{source}");
    }
    assert_eq!(forms("- [ ] [@3]"), ["item -", "box empty"]);
}

#[test]
fn a_bracket_link_has_a_path_and_maybe_a_description() {
    check(
        "a [[p q]][[https://x][d [1] e]] [[attachment:f.png]]",
        &[
            ("text", "a "),
            ("link p q None", "[[p q]]"),
            ("link https://x Some(\"d [1] e\")", "[[https://x][d [1] e]]"),
            ("text", " "),
            ("attachment attachment:f.png None", "[[attachment:f.png]]"),
        ],
    );
    // The description runs to the first closing pair.
    check(
        "[[a][b [1]]]",
        &[("link a Some(\"b [1\")", "[[a][b [1]]"), ("text", "]")],
    );
    for source in [
        "[[]]", "[[a][]]", "[[a]", "[[a[b]]", "[[a][b", "[a]", "[[a\n]]",
    ] {
        assert_eq!(forms(source), [""; 0], "{source}");
    }
}

#[test]
fn an_unclosed_bracket_does_not_stop_later_forms() {
    assert_eq!(forms("[[a[b <2026-01-02 [cite:@ [[c]]"), ["link c None"]);
    assert_eq!(
        forms("[cite: [[c]] [ <2026-01-02>"),
        ["link c None", "active None"]
    );
    assert_eq!(forms("[[ [2026-01-02]"), ["inactive None"]);
}

#[test]
fn a_citation_has_a_key() {
    check(
        "x [cite:see @a p. 1;@b] [cite/t:@c]",
        &[
            ("text", "x "),
            ("citation", "[cite:see @a p. 1;@b]"),
            ("text", " "),
            ("citation", "[cite/t:@c]"),
        ],
    );
    for source in [
        "[cite:a]",
        "[cite:@]",
        "[cite:@a",
        "[cite/:@a]",
        "[cite @a]",
        "[Cite:@a]",
    ] {
        assert_eq!(forms(source), [""; 0], "{source}");
    }
}

#[test]
fn a_timestamp_is_a_date_in_brackets() {
    check(
        "<2026-12-29 Tue 10:00-11:00 +1w -2d>--[2026-99-99]",
        &[
            (
                "active Some(\"+1w\")",
                "<2026-12-29 Tue 10:00-11:00 +1w -2d>",
            ),
            ("text", "--"),
            ("inactive None", "[2026-99-99]"),
        ],
    );
    for repeater in ["+1h", "++2d", ".+3m", "+10y"] {
        assert_eq!(
            forms(&format!("<2026-01-02 {repeater}>")),
            [format!("active Some({repeater:?})")]
        );
    }
    for source in ["<2026-01-02 +1x>", "<2026-01-02 1w>", "<2026-01-02 +w>"] {
        assert_eq!(forms(source), ["active None"], "{source}");
    }
    for source in [
        "<2026-1-02>",
        "<2026-01-02x>",
        "<2026-01-02]",
        "<2026-01-02 [a]>",
        "<%%(x)>",
    ] {
        assert_eq!(forms(source), [""; 0], "{source}");
    }
}

#[test]
fn other_elements_are_text_or_directives() {
    assert_eq!(
        forms(": fixed\n-----\nCLOCK: x\n#+call: f()\n{{{m(a)}}}"),
        ["directive call=f()"]
    );
}
