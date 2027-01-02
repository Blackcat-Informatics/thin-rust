// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Collections, keys, properties and documents.

use crate::{
    DOC, END, FLOW_MAP, FLOW_SEQ, MAP, MAP_END, NONE, OPEN, SEQ, SEQ_END, anchor, document,
    mapping, plain, scalar, sequence, stream, tag, text,
};
use thin_rust_yaml::{Event, Layout, Properties, Style, Workspace, Writer};

#[test]
#[expect(clippy::too_many_lines, reason = "one table of cases")]
fn collections_follow_the_indentation_rules() {
    let both = Properties {
        anchor: Some("x"),
        tag: Some("!t"),
    };
    let cases: &[(&str, &[Event<'_>], &str)] = &[
        ("[183]", &[SEQ, text("a"), text("b"), SEQ_END], "- a\n- b\n"),
        (
            "[187]",
            &[MAP, text("a"), plain("1"), text("b"), plain("2"), MAP_END],
            "a: 1\nb: 2\n",
        ),
        (
            "[185], [186] compact sequence",
            &[SEQ, SEQ, text("a"), text("b"), SEQ_END, text("c"), SEQ_END],
            "- - a\n  - b\n- c\n",
        ),
        (
            "[185], [195] compact mapping",
            &[
                SEQ,
                MAP,
                text("a"),
                plain("1"),
                text("b"),
                plain("2"),
                MAP_END,
                SEQ_END,
            ],
            "- a: 1\n  b: 2\n",
        ),
        (
            "[201] the sequence of a key at the column of the key",
            &[
                MAP,
                text("k"),
                SEQ,
                text("a"),
                SEQ_END,
                text("l"),
                text("b"),
                MAP_END,
            ],
            "k:\n- a\nl: b\n",
        ),
        (
            "[194] the mapping of a key",
            &[
                MAP,
                text("k"),
                MAP,
                text("a"),
                SEQ,
                text("b"),
                SEQ_END,
                MAP_END,
                MAP_END,
            ],
            "k:\n  a:\n  - b\n",
        ),
        (
            "[185], [201] both in one item",
            &[
                SEQ,
                MAP,
                text("k"),
                SEQ,
                MAP,
                text("a"),
                text("b"),
                MAP_END,
                SEQ_END,
                MAP_END,
                SEQ_END,
            ],
            "- k:\n  - a: b\n",
        ),
        (
            "[137], [140] empty collections",
            &[SEQ, SEQ, SEQ_END, MAP, MAP_END, SEQ_END],
            "- []\n- {}\n",
        ),
        (
            "[137], [140] empty values",
            &[
                MAP,
                text("a"),
                SEQ,
                SEQ_END,
                text("b"),
                MAP,
                MAP_END,
                MAP_END,
            ],
            "a: []\nb: {}\n",
        ),
        ("[137] an empty root", &[SEQ, SEQ_END], "[]\n"),
        (
            "[137], [140] flow",
            &[
                FLOW_MAP,
                text("a"),
                SEQ,
                plain("1"),
                plain("2"),
                SEQ_END,
                text("b"),
                MAP,
                MAP_END,
                MAP_END,
            ],
            "{a: [1, 2], b: {}}\n",
        ),
        (
            "[185] flow inside block",
            &[SEQ, FLOW_SEQ, text("a"), SEQ_END, text("b"), SEQ_END],
            "- [a]\n- b\n",
        ),
        (
            "[106] empty nodes",
            &[SEQ, plain(""), MAP, text("a"), plain(""), MAP_END, SEQ_END],
            "-\n- a:\n",
        ),
        (
            "[145], [147] empty values in flow",
            &[
                FLOW_MAP,
                text("a"),
                plain(""),
                text("b"),
                plain(""),
                MAP_END,
            ],
            "{a: , b: }\n",
        ),
        (
            "[96], [200] properties of block collections",
            &[
                sequence(both, Layout::Block),
                mapping(anchor("y"), Layout::Block),
                text("a"),
                sequence(tag("!s"), Layout::Block),
                text("b"),
                SEQ_END,
                MAP_END,
                SEQ_END,
            ],
            "&x !t\n- &y\n  a: !s\n  - b\n",
        ),
        (
            "[96], [161] properties of other nodes",
            &[
                SEQ,
                scalar(both, "a", Style::Text),
                sequence(both, Layout::Flow),
                SEQ_END,
                scalar(both, "", Style::Plain),
                SEQ_END,
            ],
            "- &x !t a\n- &x !t []\n- &x !t\n",
        ),
    ];
    for (source, events, expected) in cases {
        assert_eq!(document(events).as_deref(), Ok(*expected), "{source}");
    }
}

#[test]
#[expect(clippy::too_many_lines, reason = "one table of cases")]
fn keys_are_implicit_where_the_grammar_allows_it() {
    let v = text("v");
    let cases: &[(&str, &[Event<'_>], &str)] = &[
        (
            "[189], [190] a sequence as a key",
            &[
                MAP,
                SEQ,
                text("a"),
                text("b"),
                SEQ_END,
                v,
                text("c"),
                v,
                MAP_END,
            ],
            "? - a\n  - b\n: v\nc: v\n",
        ),
        (
            "[189], [191] block key and value",
            &[
                MAP,
                MAP,
                text("a"),
                v,
                MAP_END,
                MAP,
                text("b"),
                v,
                MAP_END,
                MAP_END,
            ],
            "? a: v\n: b: v\n",
        ),
        (
            "[189] properties of a block key",
            &[
                MAP,
                sequence(anchor("x"), Layout::Auto),
                text("a"),
                SEQ_END,
                v,
                MAP_END,
            ],
            "? &x\n  - a\n: v\n",
        ),
        (
            "[189] a literal as a key",
            &[MAP, scalar(NONE, "a\n", Style::Literal), v, MAP_END],
            "? |\n  a\n: v\n",
        ),
        (
            "[154], [189] two lines",
            &[MAP, scalar(NONE, "a\nb", Style::SingleQuoted), v, MAP_END],
            "? 'a\n\n  b'\n: v\n",
        ),
        (
            "[143] the same in flow",
            &[
                FLOW_MAP,
                scalar(NONE, "a\nb", Style::SingleQuoted),
                v,
                MAP_END,
            ],
            "{? 'a\n\n  b': v}\n",
        ),
        (
            "[143] a collection as a key in flow",
            &[FLOW_MAP, SEQ, text("a"), SEQ_END, v, MAP_END],
            "{? [a]: v}\n",
        ),
        (
            "[189] an empty key",
            &[MAP, plain(""), v, MAP_END],
            "?\n: v\n",
        ),
        (
            "[143] an empty key in flow",
            &[FLOW_MAP, plain(""), v, MAP_END],
            "{? : v}\n",
        ),
        (
            "[102], [104] an alias keeps a colon",
            &[
                MAP,
                text("a"),
                scalar(anchor("x"), "b", Style::Text),
                Event::Alias("x"),
                v,
                MAP_END,
            ],
            "a: &x b\n*x : v\n",
        ),
        (
            "[102] and so does an anchor",
            &[MAP, scalar(anchor("x"), "", Style::Plain), v, MAP_END],
            "&x : v\n",
        ),
        (
            "[189] a double-quoted key with a line break",
            &[MAP, text("a\tb\n"), v, MAP_END],
            "? \"a\\tb\\n\"\n: v\n",
        ),
        (
            "[127] a flow indicator in a plain key",
            &[MAP, text("a,b"), text("a,b"), MAP_END],
            "a,b: a,b\n",
        ),
    ];
    for (source, events, expected) in cases {
        assert_eq!(document(events).as_deref(), Ok(*expected), "{source}");
    }
}

/// An implicit key has at most 1024 characters, each of any length in bytes [154].
#[test]
fn a_long_key_is_explicit() {
    let key = |value: &str, style, properties| {
        document(&[
            FLOW_MAP,
            scalar(properties, value, style),
            text("v"),
            MAP_END,
        ])
    };
    for (value, style, spelled) in [
        ("é".repeat(1024), Style::Text, "é".repeat(1024)),
        // The quotes, the doubled apostrophe and the escape count.
        (
            "k".repeat(1020) + "'",
            Style::SingleQuoted,
            format!("'{}'''", "k".repeat(1020)),
        ),
        (
            "k".repeat(1020) + "\t",
            Style::DoubleQuoted,
            format!("\"{}\\t\"", "k".repeat(1020)),
        ),
    ] {
        assert_eq!(key(&value, style, NONE), Ok(format!("{{{spelled}: v}}\n")));
        let longer = key(&format!("{value}k"), style, NONE);
        assert!(longer.is_ok_and(|text| text.starts_with("{? ")));
    }
    // So do the properties and the white space after each: `!t ` takes three.
    for (count, mark) in [(1021, ""), (1022, "? ")] {
        let value = "k".repeat(count);
        assert_eq!(
            key(&value, Style::Text, tag("!t")),
            Ok(format!("{{{mark}!t {value}: v}}\n"))
        );
    }
}

/// A block mapping keeps the limit of the writer that callers used, run as a black box:
/// 128 bytes of the value, without its quotes and escapes.
#[test]
fn a_key_of_more_than_128_bytes_is_explicit_in_block() {
    for (value, open, close) in [
        ("k".repeat(128), "", ""),
        ("é".repeat(64), "", ""),
        (format!("a: {}", "k".repeat(125)), "'", "'"),
    ] {
        for (extra, mark, colon) in [("", "", ""), ("k", "? ", "\n")] {
            assert_eq!(
                document(&[MAP, text(&format!("{value}{extra}")), text("v"), MAP_END]),
                Ok(format!("{mark}{open}{value}{extra}{close}{colon}: v\n"))
            );
        }
    }
    // The grammar still counts the properties.
    let name = "x".repeat(1024);
    assert_eq!(
        document(&[
            MAP,
            scalar(anchor(&name), "k", Style::Text),
            text("v"),
            MAP_END
        ]),
        Ok(format!("? &{name} k\n: v\n"))
    );
}

#[test]
fn tags_take_the_shortest_form_that_reads_back() {
    let cases = [
        (
            "[99], [91] the secondary handle",
            "tag:yaml.org,2002:str",
            "!!str a\n",
        ),
        ("[99], [90] the primary handle", "!local", "!local a\n"),
        ("[100]", "!", "! a\n"),
        (
            "[98] a global tag",
            "tag:example.com,2026:x",
            "!<tag:example.com,2026:x> a\n",
        ),
        ("[40] no `!` in a suffix", "!a!b", "!<!a!b> a\n"),
        ("[40] no flow indicator in a suffix", "!a,b", "!<!a,b> a\n"),
        ("[39] an escape stays as it is", "!a%20b", "!<!a%20b> a\n"),
    ];
    for (source, name, expected) in cases {
        let events = [scalar(tag(name), "a", Style::Text)];
        assert_eq!(document(&events).as_deref(), Ok(expected), "{source}");
    }
}

#[test]
fn documents_get_the_markers_that_they_need() {
    let start = Event::DocumentStart { explicit: true };
    let end = Event::DocumentEnd { explicit: true };
    let a = text("a");
    let cases: &[(&str, &[Event<'_>], &str)] = &[
        ("[211] no document", &[], ""),
        ("[207] a bare document", &[DOC, a, END], "a\n"),
        ("[208], [205]", &[start, a, end], "---\na\n...\n"),
        (
            "[211] a later document",
            &[DOC, a, END, DOC, a, END],
            "a\n---\na\n",
        ),
        (
            "[211] after an end marker",
            &[DOC, a, end, DOC, a, END],
            "a\n...\n---\na\n",
        ),
        (
            "[208] an empty root",
            &[DOC, plain(""), END, DOC, plain(""), END],
            "---\n---\n",
        ),
        (
            "[208] one marker for an empty root",
            &[start, plain(""), END],
            "---\n",
        ),
        (
            "[161] an empty root with a tag",
            &[DOC, scalar(tag("!t"), "", Style::Plain), END],
            "!t\n",
        ),
    ];
    for (source, events, expected) in cases {
        assert_eq!(stream(events, OPEN).as_deref(), Ok(*expected), "{source}");
    }
}

/// An alias refers to the latest earlier node with the anchor (7.1), which may be one
/// that is still open, and no anchor outlives its document (3.2.2.2).
#[test]
fn an_alias_finds_an_open_node_and_a_repeated_anchor() {
    let events = [
        sequence(anchor("x"), Layout::Auto),
        Event::Alias("x"),
        scalar(anchor("x"), "a", Style::Text),
        Event::Alias("x"),
        SEQ_END,
    ];
    assert_eq!(document(&events).as_deref(), Ok("&x\n- *x\n- &x a\n- *x\n"));
}

/// The state of each open collection comes back after deeper ones close. The depths
/// cross each place where the packed state moves to the heap.
#[test]
fn deep_collections_close_in_order() {
    for depth in [1_usize, 15, 16, 17, 32, 33, 1000] {
        let mut events = Vec::new();
        let mut expected = String::from("- ");
        for level in 0..depth {
            events.push(if level % 2 == 0 { SEQ } else { MAP });
            if level % 2 == 1 {
                events.push(text("k"));
                // The next sequence stands at the column of the key [201].
                expected.push_str("k:");
                if level + 1 < depth {
                    let column = 2 * level.div_ceil(2);
                    expected.extend(["\n", &" ".repeat(column), "- "]);
                }
            }
        }
        events.push(text("v"));
        expected.push_str(if depth % 2 == 0 { " v\n" } else { "v\n" });
        for level in (0..depth).rev() {
            let column = 2 * level.div_ceil(2);
            events.push(if level % 2 == 0 { text("s") } else { text("l") });
            let pad = " ".repeat(column);
            if level % 2 == 0 {
                expected.extend([&pad, "- s\n"]);
                events.push(SEQ_END);
            } else {
                events.push(text("m"));
                expected.extend([&pad, "l: m\n"]);
                events.push(MAP_END);
            }
        }
        assert_eq!(document(&events), Ok(expected), "depth {depth}");
    }
}

/// A workspace changes no output, and draining after each event gives the same stream.
#[test]
fn a_reused_workspace_and_a_drain_change_no_byte() {
    let events = [
        DOC,
        MAP,
        text("k"),
        sequence(anchor("x"), Layout::Auto),
        text("a\nb\n"),
        Event::Alias("x"),
        SEQ_END,
        MAP_END,
        END,
    ];
    let expected = "k: &x\n- |\n  a\n  b\n- *x\n";
    let mut workspace = Workspace::default();
    for refused in [true, false, false] {
        let mut out = String::from("kept");
        let mut sent = String::new();
        let mut writer = Writer::new(&mut out, OPEN, &mut workspace);
        for event in &events {
            writer.event(event).unwrap();
            // A receiver that fails gets the same bytes again.
            let _: Result<(), ()> = writer.drain(|_| Err(()));
            writer
                .drain(|part| {
                    sent.push_str(part);
                    Ok::<_, ()>(())
                })
                .unwrap();
        }
        assert_eq!(writer.written(), expected.len() as u64);
        if refused {
            writer.event(&SEQ_END).unwrap_err();
            drop(writer);
        } else {
            writer.finish().unwrap();
        }
        assert_eq!((sent.as_str(), out.as_str()), (expected, "kept"));
    }
    assert!(workspace.retained_bytes() > 0);
    workspace.release();
    assert_eq!(workspace.retained_bytes(), 0);
}
