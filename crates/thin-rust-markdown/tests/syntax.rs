// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The structure that CommonMark 0.31.2 and the GitHub extensions give to a text.

#![forbid(unsafe_code)]

use std::fmt::Write as _;

use thin_rust_markdown::{Event, Limits, Tag, filtered_tags, parse};

const WIDE: Limits = Limits {
    length: 1 << 20,
    depth: 64,
    definitions: 64,
    nodes: 1 << 20,
};

fn name(name: &str) -> Option<&'static str> {
    match name {
        "amp" => Some("&"),
        "copy" => Some("©"),
        "nbsp" => Some("\u{a0}"),
        _ => None,
    }
}

fn target(label: &str, destination: &str, title: Option<&str>) -> String {
    title.map_or_else(
        || format!("{label}<{destination}>"),
        |title| format!("{label}<{destination} {title:?}>"),
    )
}

fn label(tag: &Tag<'_>) -> String {
    match *tag {
        Tag::List {
            start,
            marker,
            tight,
        } => {
            let start = start.map_or_default(|start| start.to_string());
            let tight = if tight { "tight" } else { "loose" };
            format!("{tight}{start}{marker}")
        }
        Tag::BlockQuote => "quote".into(),
        Tag::Item => "item".into(),
        Tag::Paragraph => "p".into(),
        Tag::Heading { level } => format!("h{level}"),
        Tag::CodeBlock { info: None } => "indented".into(),
        Tag::CodeBlock { info: Some(info) } => format!("fenced<{info}>"),
        Tag::HtmlBlock => "html".into(),
        Tag::Table { columns } => format!("table{columns}"),
        Tag::TableRow { header: true } => "head".into(),
        Tag::TableRow { header: false } => "row".into(),
        Tag::TableCell { alignment } => format!("{alignment:?}").to_lowercase(),
        Tag::Emphasis => "em".into(),
        Tag::Strong => "strong".into(),
        Tag::Strikethrough => "del".into(),
        Tag::Link {
            kind,
            destination,
            title,
        } => target(&format!("{kind:?}"), destination, title),
        Tag::Image {
            kind,
            destination,
            title,
        } => target(&format!("{kind:?}Image"), destination, title),
    }
}

/// Writes the events of a text on one line, and checks that each range is inside the
/// one around it and after the one before it.
fn outline(source: &str) -> String {
    let document = match parse(source, WIDE, name) {
        Ok(document) => document,
        Err(refusal) => unreachable!("{refusal}: {source:?}"),
    };
    let mut out = String::new();
    let mut open = vec![(0..source.len(), 0)];
    for (event, range) in document.events() {
        if let Event::End(_) = event {
            assert_eq!(open.pop().map(|top| top.0), Some(range));
            out.push(']');
            continue;
        }
        if let Some((outer, before)) = open.last_mut() {
            assert!(*before <= range.start, "{event:?} in {source:?}");
            assert!(range.end <= outer.end, "{event:?} in {source:?}");
            *before = range.end;
        }
        if !(out.is_empty() || out.ends_with('[')) {
            out.push(' ');
        }
        let written = match event {
            Event::Start(tag) => {
                open.push((range.clone(), range.start));
                write!(out, "{}[", label(&tag))
            }
            Event::Text(text) => write!(out, "{text:?}"),
            Event::Code(text) => write!(out, "code{text:?}"),
            Event::Html(text) => write!(out, "raw{text:?}"),
            Event::Definition {
                label,
                destination,
                title,
            } => out.write_str(&target(&format!("{label}="), destination, title)),
            Event::TaskMarker { checked } => write!(out, "task:{checked}"),
            other => write!(out, "{other:?}"),
        };
        assert!(written.is_ok());
    }
    out
}

/// Gives the source of each event but the ends.
fn spans(source: &str) -> Vec<&str> {
    match parse(source, WIDE, name) {
        Ok(document) => document
            .events()
            .filter(|(event, _)| !matches!(event, Event::End(_)))
            .filter_map(|(_, range)| source.get(range))
            .collect(),
        Err(refusal) => unreachable!("{refusal}: {source:?}"),
    }
}

/// The cases of one rule: each source with its outline.
type Rule = (&'static str, &'static [(&'static str, &'static str)]);

const RULES: &[Rule] = &[
    (
        "every line ending and the end of the text end a line",
        &[
            (
                "a\rb\r\nc\nd",
                r#"p["a" SoftBreak "b" SoftBreak "c" SoftBreak "d"]"#,
            ),
            ("~~~\ra\r\n\r~~~", r#"fenced<>["a" "\n" "\n"]"#),
        ],
    ),
    (
        "a nul becomes a replacement character everywhere",
        &[
            ("a\0b", "p[\"a\u{fffd}b\"]"),
            ("`\0`", "p[code\"\u{fffd}\"]"),
            ("    \0a", "indented[\"\u{fffd}\" \"a\"]"),
            ("[a](\0 '\0')", "p[Inline<\u{fffd} \"\u{fffd}\">[\"a\"]]"),
            // The replacement is a symbol, so a delimiter beside it is not inside a word.
            ("a*\0*", "p[\"a*\u{fffd}*\"]"),
        ],
    ),
    (
        "a tab that a container shares gives its other columns to the code",
        &[
            (">\t\tx", r#"quote[indented["  " "x"]]"#),
            ("-\t\tx", r#"tight-[item[indented["  " "x"]]]"#),
            ("- a\n\n\tb", r#"loose-[item[p["a"] p["b"]]]"#),
        ],
    ),
    (
        "a blank line loosens only the list whose children it separates",
        &[
            (
                "- p\n  - q\n\n     r\n- s",
                r#"tight-[item[p["p"] loose-[item[p["q"] p["r"]]]] item[p["s"]]]"#,
            ),
            (
                "- a\n-\n\n- b",
                r#"loose-[item[p["a"]] item[] item[p["b"]]]"#,
            ),
            // CommonMark 0.31.2 example 317: a definition after a blank line loosens its item.
            (
                "- m\n- n\n\n  [tag]: /dst\n- o",
                r#"loose-[item[p["m"]] item[p["n"] tag=</dst>] item[p["o"]]]"#,
            ),
            (
                "- > a\n  >\n- b",
                r#"tight-[item[quote[p["a"]]] item[p["b"]]]"#,
            ),
            (
                "- ```\n\n  ```\n- b",
                r#"tight-[item[fenced<>["\n"]] item[p["b"]]]"#,
            ),
            ("- a\n\nb", r#"tight-[item[p["a"]]] p["b"]"#),
        ],
    ),
    (
        "a list changes with its marker and interrupts a paragraph from one",
        &[
            (
                "1. a\n1. b\n7) c",
                r#"tight1.[item[p["a"]] item[p["b"]]] tight7)[item[p["c"]]]"#,
            ),
            (
                "a\n2. b\n*\n1. c",
                r#"p["a" SoftBreak "2. b" SoftBreak "*"] tight1.[item[p["c"]]]"#,
            ),
            ("1234567890. a", r#"p["1234567890. a"]"#),
            ("-\n\n  a", r#"tight-[item[]] p["a"]"#),
        ],
    ),
    (
        "a paragraph continues without the markers and other blocks do not",
        &[
            ("> - a\nb", r#"quote[tight-[item[p["a" SoftBreak "b"]]]]"#),
            ("> a\n===", r#"quote[p["a" SoftBreak "==="]]"#),
            ("> a\n---", r#"quote[p["a"]] ThematicBreak"#),
            ("> ```\nb", r#"quote[fenced<>[]] p["b"]"#),
        ],
    ),
    (
        "definitions leave the paragraph that they begin",
        &[
            (
                "[a]: <b c> 'd\ne'\n[f]:\ng\nh [a] [F][] [i][f]",
                r#"a=<b c "d\ne"> f=<g> p["h " Shortcut<b c "d\ne">["a"] " " Collapsed<g>["F"] " " Full<g>["i"]]"#,
            ),
            ("[a]: /b 'c' d", r#"p["[a]: /b 'c' d"]"#),
            (
                "[a]: /b 'c\n   d'\n\n[a]",
                r#"a=</b "c\nd"> p[Shortcut</b "c\nd">["a"]]"#,
            ),
            ("[a]: /b\n'c' d", r#"a=</b> p["'c' d"]"#),
            ("[a]: /b\n===", r#"a=</b> p["==="]"#),
            ("[a]: /b\n- c", r#"a=</b> tight-[item[p["c"]]]"#),
            (
                "[a]: /b\n-\n[a]",
                r#"a=</b> tight-[item[]] p[Shortcut</b>["a"]]"#,
            ),
        ],
    ),
    (
        "labels match under the full case fold and the first one counts",
        &[(
            "[Stra\u{1e9e}e  \n x]\n\n[STRASSE X]: 1\n[stra\u{df}e x]: 2",
            "p[Shortcut<1>[\"Stra\u{1e9e}e\" HardBreak \"x\"]] STRASSE X=<1> stra\u{df}e x=<2>",
        )],
    ),
    (
        "html blocks end where their kind does",
        &[
            (
                "<pre>\n\n*a*</PRE> b\nc",
                r#"html[raw"<pre>\n\n*a*</PRE> b\n"] p["c"]"#,
            ),
            ("a\n<div\n\nb", r#"p["a"] html[raw"<div\n"] p["b"]"#),
            // The indentation of the first line belongs to the block.
            (
                "  <div>\n   a\n\n>  <!-- b -->",
                r#"html[raw"  <div>\n   a\n"] quote[html[raw" <!-- b -->"]]"#,
            ),
            (
                "a\n<b>\n\n<b>\nc",
                r#"p["a" SoftBreak raw"<b>"] html[raw"<b>\nc"]"#,
            ),
            (
                "> <!-- a\n> b\nc",
                r#"quote[html[raw"<!-- a\n" raw"b\n"]] p["c"]"#,
            ),
        ],
    ),
    (
        "emphasis matches the nearest opener that the rules allow",
        &[
            ("***a** b*", r#"p[em[strong["a"] " b"]]"#),
            ("**a*b**", r#"p[strong["a*b"]]"#),
            ("*a**b*", r#"p[em["a**b"]]"#),
            ("a_b_ _c_d_", r#"p["a_b_ " em["c_d"]]"#),
            ("*a [b*](/c)", r#"p["*a " Inline</c>["b*"]]"#),
            // A pound sign and a left quotation mark are punctuation, a letter is not.
            ("a*\u{a3}b* a*\u{e9}*", "p[\"a*\u{a3}b* a\" em[\"\u{e9}\"]]"),
        ],
    ),
    (
        "strikethrough takes one or two tildes on both sides",
        &[
            ("~a~ ~~b~~", r#"p[del["a"] " " del["b"]]"#),
            ("~a~~ ~~~b~~~", r#"p["~a~~ ~~~b~~~"]"#),
            ("*~~a*~~", r#"p[em["~~a"] "~~"]"#),
            // Emphasis comes first where the two cross, whichever opens first.
            ("~~*a~~*", r#"p["~~" em["a~~"]]"#),
            // Nested and adjacent spans do not cross.
            ("~~*a*~~ *~~b~~*", r#"p[del[em["a"]] " " em[del["b"]]]"#),
            ("**a**~~b~~", r#"p[strong["a"] del["b"]]"#),
        ],
    ),
    (
        "code spans and raw html bind before links and emphasis",
        &[
            ("[a`](/b)`", r#"p["[a" code"](/b)"]"#),
            ("`` a ` b\nc ``", r#"p[code"a ` b c"]"#),
            ("\\`a``b`", r#"p["`a``b`"]"#),
            ("*<a b=\"*\">", r#"p["*" raw"<a b=\"*\">"]"#),
            ("a<!-->b<!--->", r#"p["a" raw"<!-->" "b" raw"<!--->"]"#),
            ("<a b='c'd>", r#"p["<a b='c'd>"]"#),
        ],
    ),
    (
        "a link holds no link and an image may",
        &[
            ("[a [b](/c) d](/e)", r#"p["[a " Inline</c>["b"] " d](/e)"]"#),
            (
                "![a [b](/c)](/d)",
                r#"p[InlineImage</d>["a " Inline</c>["b"]]]"#,
            ),
            (
                "[a <http://b>](/c)",
                r#"p["[a " Autolink<http://b>["http://b"] "](/c)"]"#,
            ),
            // Only the target of a link that counts is no text.
            ("[a\x5d(`)`", r#"p[Inline<`>["a"] "`"]"#),
            (
                "[a [b\x5d(/c)\x5d(`/d)`",
                r#"p["[a " Inline</c>["b"] "](" code"/d)"]"#,
            ),
        ],
    ),
    (
        "references and escapes are decoded outside code",
        &[
            (
                "&copy;&#35;&#x1F600;&#0;&#x110000; &nope; &#12345678; \\& `&copy;`",
                "p[\"©\" \"#\" \"\u{1f600}\" \"\u{fffd}\" \"\u{fffd}\" \" &nope; &#12345678; \" \"& \" code\"&copy;\"]",
            ),
            (
                "[a](/b&amp;\\)c 'd\\'&copy;')",
                r#"p[Inline</b&)c "d'©">["a"]]"#,
            ),
            ("``` a&amp;\\~b c\n", r"fenced<a&~b c>[]"),
            (
                "<http://a/?b&amp;c\\d>",
                r#"p[Autolink<http://a/?b&c\d>["http://a/?b" "&" "c\\d"]]"#,
            ),
        ],
    ),
    (
        "a table takes the last line of a paragraph as its header",
        &[
            (
                "a\nb | `c\\|d`\n:-: | -:\ne\nf|g|h\n\ni",
                r#"p["a"] table2[head[center["b"] right[code"c|d"]] row[center["e"] right[]] row[center["f"] right["g"]]] p["i"]"#,
            ),
            ("|a|b|\n|-|", r#"p["|a|b|" SoftBreak "|-|"]"#),
            ("|a|\n|-|\n> b", r#"table1[head[none["a"]]] quote[p["b"]]"#),
            ("a\n---", r#"h2["a"]"#),
            ("|\n|", r#"p["|" SoftBreak "|"]"#),
        ],
    ),
    (
        "a task marker begins the first paragraph of an item",
        &[
            (
                "- [ ] a\n- [X]  *b*\n- [x]c\n- [ ]",
                r#"tight-[item[p[task:false "a"]] item[p[task:true em["b"]]] item[p["[x]c"]] item[p["[ ]"]]]"#,
            ),
            ("[x] a", r#"p["[x] a"]"#),
            ("- a\n\n  [x] b", r#"loose-[item[p["a"] p["[x] b"]]]"#),
        ],
    ),
    (
        "extended autolinks leave out what belongs to the sentence",
        &[
            (
                "(www.a.b/c_(d)). x",
                r#"p["(" ExtendedAutolink<http://www.a.b/c_(d)>["www.a.b/c_(d)"] "). x"]"#,
            ),
            (
                "https://a.b?c&copy; http://a_b.c awww.a.b",
                r#"p[ExtendedAutolink<https://a.b?c>["https://a.b?c"] "©" " http://a_b.c awww.a.b"]"#,
            ),
            (
                "*a+b@c.d.* e@f.g_ xmpp:h@i.j/k/l",
                r#"p[em[ExtendedAutolink<mailto:a+b@c.d>["a+b@c.d"] "."] " e@f.g_ " ExtendedAutolink<xmpp:h@i.j/k>["xmpp:h@i.j/k"] "/l"]"#,
            ),
        ],
    ),
    (
        "a written link takes the place of an extended autolink in it",
        &[
            ("[d www.a.b](/c)", r#"p[Inline</c>["d " "www.a.b"]]"#),
            ("[*d@e.f*](/c)", r#"p[Inline</c>[em["d@e.f"]]]"#),
            (
                "[d www.a.b]",
                r#"p["[d " ExtendedAutolink<http://www.a.b>["www.a.b"] "]"]"#,
            ),
        ],
    ),
];

#[test]
fn each_rule_gives_its_structure() {
    for (rule, cases) in RULES {
        for (source, expected) in *cases {
            assert_eq!(outline(source), *expected, "{rule}: {source:?}");
        }
    }
}

#[test]
fn a_range_quotes_what_a_node_was_written_as() {
    assert_eq!(
        spans("> - a \\* [b](c \"d\")  \n>   e &amp; **f**\r\n"),
        [
            "> - a \\* [b](c \"d\")  \n>   e &amp; **f**",
            "- a \\* [b](c \"d\")  \n>   e &amp; **f**",
            "- a \\* [b](c \"d\")  \n>   e &amp; **f**",
            "a \\* [b](c \"d\")  \n>   e &amp; **f**",
            "a ",
            "\\* ",
            "[b](c \"d\")",
            "b",
            "  \n",
            "e ",
            "&amp;",
            " ",
            "**f**",
            "f",
        ]
    );
}

#[test]
fn a_code_block_holds_its_last_line_ending_and_a_paragraph_does_not() {
    assert_eq!(spans("```\na\n"), ["```\na\n", "a\n"]);
    assert_eq!(spans("```\na\n```\n"), ["```\na\n```\n", "a\n"]);
    assert_eq!(spans("a \n"), ["a", "a"]);
}

#[test]
fn a_label_has_at_most_999_characters() {
    let label = "\u{e9}".repeat(999);
    let found = outline(&format!("[{label}]\n\n[{label}]: a"));
    assert!(found.starts_with("p[Shortcut<a>["));
    let found = outline(&format!("[{label}b]\n\n[{label}b]: a"));
    assert!(!found.contains('<'));
}

#[test]
fn the_tag_filter_finds_whole_names_in_any_case() {
    let found: Vec<usize> = filtered_tags("<Title><titles></script ><xmp").collect();
    assert_eq!(found, [0, 15, 25]);
}

/// Each construct's output grows at most linearly with its input. The test counts events,
/// so it catches output that grows faster than the input. It does not measure time: inline
/// scanning is not timed here, so work that grows without output is not caught by this test.
#[test]
fn output_grows_at_most_linearly_for_each_unfinished_or_nested_construct() {
    const LEN: usize = 4_000;
    let deep = Limits {
        length: usize::MAX,
        depth: usize::MAX,
        nodes: usize::MAX,
        ..WIDE
    };
    for (unit, after) in [
        // One marker alone would be a thematic break.
        ("- + ", ""),
        ("[", "]"),
        ("[[a](/b)", ""),
        ("[](/", ""),
        ("[a](b 'c [a](b \"d ", ""),
        ("x <!-- <? <![CDATA[ <!a ", ""),
        ("x <a b='\" c=\" ", ""),
        ("`a``b", ""),
        ("*a_ **b", " c*"),
        ("www._", ""),
        ("a@b_", "@"),
        // A table with a fixed number of columns and a short row.
        ("a|b\n-|-\nc\n", ""),
    ] {
        // Doubling the input may at most double the events, plus a constant.
        // Output that grows faster than the input breaks this bound.
        let count = |repeats: usize| {
            let source = unit.repeat(repeats * LEN / unit.len()) + &after.repeat(repeats * LEN);
            parse(&source, deep, name).map(|document| document.events().count())
        };
        let (Ok(once), Ok(twice)) = (count(1), count(2)) else {
            unreachable!("{unit:?} is accepted at both sizes")
        };
        assert!(
            twice <= 2 * once + 64,
            "{unit:?}: {once} events became {twice}"
        );
    }
}
