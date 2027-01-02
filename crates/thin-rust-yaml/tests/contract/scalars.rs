// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The choice of style, and the spelling in each style.

use crate::types::resolved;
use crate::{FLOW_SEQ, MAP, MAP_END, NONE, SEQ, SEQ_END, document, scalar, text};
use thin_rust_yaml::{Kind, Style};

#[test]
fn text_that_a_reader_resolves_gets_quotes() {
    let words = "y Y yes Yes YES n N no No NO true True TRUE false False FALSE on On ON off Off OFF \
                 null Null NULL ~ << = .inf .Inf .INF -.inf +.INF .nan .NaN .NAN \
                 0 12 -7 +3 007 0o17 0x1F -0x_f 0b110_01 48_150 5:41:07 1. .5 -1.5 2.75e+3 1e3 \
                 48_150.25 5:41:07.5 . 0_80 1.1_ 1e_1 1e_+1 e18 e+00 -_0 0X1F 2026-1-2 2026-01-02 2026-1-2t3:04:05.1Z 2026-01-02T03:04:05-05:00";
    let resolved = resolved();
    let spaced = ["2026-01-02 03:04:05", "2026-01-02 03:04:05.5 -5"];
    for word in words.split_whitespace().chain(spaced) {
        assert!(resolved.is_match(word), "{word} is no example");
        assert_eq!(document(&[text(word)]), Ok(format!("'{word}'\n")));
        let typed = document(&[scalar(NONE, word, Style::Plain)]);
        assert_eq!(typed, Ok(format!("{word}\n")));
    }
    // None of these matches an expression, and no production asks for quotes.
    for word in
        "nUll tRUE yEs Nan nan inf .iNf 1st 12px v1.2 -a - -- 0xfg ~a +x yesterday é -no +null -~ -.nan \
         0b12 0o18 1:75 1.2:30 1e 1+1 555-1234 e_1 +2026-01-02 -_1:30 2026-01 226-01-02 2026-01-02x 2026-01-02T03:04"
            .split_whitespace()
    {
        assert!(!resolved.is_match(word), "{word} is an example");
        let expected = if word == "-" {
            "'-'\n"
        } else {
            &format!("{word}\n")
        };
        assert_eq!(document(&[text(word)]).as_deref(), Ok(expected));
    }
}

/// A text gets quotes if one of the forms of `resolved` matches it, and in no other case.
#[test]
fn numbers_and_times_get_quotes_and_near_misses_do_not() {
    let resolved = resolved();
    let mut texts = vec![String::new()];
    let mut from = 0;
    for _ in 0..4 {
        let to = texts.len();
        for at in from..to {
            for c in "018_.:-+eXbo".chars() {
                texts.push(format!("{}{c}", texts[at]));
            }
        }
        from = to;
    }
    for date in ["2026-01-02", "2026-1-2", "226-01-02", "20260-01-02"] {
        for time in [
            "",
            "x",
            "T",
            " ",
            "T03:04:05",
            "t3:4:5",
            "  3:04:05",
            "T03:04",
            " 03:04:05.",
        ] {
            for zone in [
                "", "Z", " Z", "Zx", "-05", " +5", "-05:00", " -5:3", "-0530",
            ] {
                texts.push(format!("{date}{time}{zone}"));
            }
        }
    }
    for text in texts {
        let marker = text.starts_with("---") || text.starts_with("...");
        let typed = resolved.is_match(&text);
        // A named plain style is refused where the productions ask for quotes.
        let admitted = document(&[scalar(NONE, &text, Style::Plain)]).is_ok() && !text.is_empty();
        let expected = if admitted && !marker && !typed {
            format!("{text}\n")
        } else {
            format!("'{text}'\n")
        };
        assert_eq!(document(&[self::text(&text)]), Ok(expected));
    }
}

/// The `PurRDF` writer gave these bytes, and callers hold documents that it wrote. The
/// identifiers are those of a run of that writer as a black box. The ones with `item` name
/// inputs of that run alone, and the others are in `tests/values.jsonl`.
#[test]
fn bytes_stay_those_of_the_writer_that_callers_used() {
    for (id, value, expected) in [
        ("float-text-11", "1.2.3", "1.2.3\n"),
        ("near-miss-12", "2026-01-02x", "2026-01-02x\n"),
        ("lines-05", "\n", "|2+\n\n"),
        ("lines-06", "\n\n", "|2+\n\n\n"),
    ] {
        assert_eq!(document(&[text(value)]).as_deref(), Ok(expected), "{id}");
    }
    for (id, value, expected) in [
        ("item-lines-01", "\n", "|2+\n\n"),
        ("item-lines-04", "\na\n", "|2\n\n  a\n"),
        ("item-lines-06", " a\nb", "|2-\n   a\n  b\n"),
        ("item-lines-08", "\n a", "|2-\n\n   a\n"),
        ("item-lines-10", " \na", "\" \\na\"\n"),
        ("item-lines-14", "a\nb\n\n", "|+\n  a\n  b\n\n"),
        ("item-lines-16", "a\tb\nc", "\"a\\tb\\nc\"\n"),
        ("item-lines-18", "a\u{85}\nb", "\"a\\N\\nb\"\n"),
    ] {
        let item = document(&[SEQ, text(value), SEQ_END]);
        assert_eq!(item, Ok(format!("- {expected}")), "{id}");
        let key = document(&[MAP, text(value), scalar(NONE, "1", Style::Plain), MAP_END]);
        assert_eq!(key, Ok(format!("? {expected}: 1\n")), "{id} as a key");
    }
    for (id, key, expected) in [
        ("key-06", "a\nb", "? |-\n  a\n  b\n: 1\n"),
        ("key-08", "a,b", "a,b: 1\n"),
    ] {
        let events = [MAP, text(key), scalar(NONE, "1", Style::Plain), MAP_END];
        assert_eq!(document(&events).as_deref(), Ok(expected), "{id}");
    }
}

/// Each value as an item of a block sequence and of a flow sequence.
#[test]
fn text_is_plain_only_where_the_productions_admit_it() {
    let cases = [
        ("[130] `:` before text", "a:b", "a:b", "a:b"),
        ("[130] `:` before white space", "a: b", "'a: b'", "'a: b'"),
        ("[130] `:` at the end", "a:", "'a:'", "'a:'"),
        ("[130] `#` after text", "a#b", "a#b", "a#b"),
        ("[130] `#` after white space", "a #b", "'a #b'", "'a #b'"),
        ("[126] `-` before text", "-a", "-a", "-a"),
        ("[126] `-` before white space", "- a", "'- a'", "'- a'"),
        ("[126] `?` before text", "?a", "?a", "?a"),
        ("[126] `:` before text", ":a", ":a", ":a"),
        ("[126], [129] before a flow indicator", "-,", "-,", "'-,'"),
        ("[129] a flow indicator inside", "a,b", "a,b", "'a,b'"),
        ("[129] brackets inside", "a[0]{b}", "a[0]{b}", "'a[0]{b}'"),
        ("[131] white space at the start", " a", "' a'", "' a'"),
        ("[131] white space at the end", "a ", "'a '", "'a '"),
        ("[120] an apostrophe", "'a'", "'''a'''", "'''a'''"),
        ("[120] the empty text", "", "''", "''"),
        ("[206] a marker", "---", "'---'", "'---'"),
        ("[206] a marker", "... a", "'... a'", "'... a'"),
        ("README, a tab", "a\tb", r#""a\tb""#, r#""a\tb""#),
    ];
    for (source, value, block, flow) in cases {
        let expected = Ok(format!("- {block}\n"));
        assert_eq!(document(&[SEQ, text(value), SEQ_END]), expected, "{source}");
        let expected = Ok(format!("[{flow}]\n"));
        assert_eq!(
            document(&[FLOW_SEQ, text(value), SEQ_END]),
            expected,
            "{source}"
        );
    }
    // The other indicators [22] begin no plain scalar.
    for first in ",[]{}#&*!|>%@`\"".chars() {
        let value = format!("{first}a");
        assert_eq!(document(&[text(&value)]), Ok(format!("'{value}'\n")));
    }
}

/// Escapes [42] to [61], and the edges of the printable characters [1].
#[test]
fn characters_outside_the_printable_set_are_escaped() {
    let cases = [
        ("\0\u{7}\u{8}\t\n\u{B}\u{C}\r\u{1B}", r"\0\a\b\t\n\v\f\r\e"),
        ("\r\"\\/", r#"\r\"\\/"#),
        ("\u{85}\u{A0}\u{2028}\u{2029}", "\\N\u{A0}\\L\\P"),
        ("\u{1}\u{1F}\u{7F}\u{80}\u{9F}", r"\x01\x1F\x7F\x80\x9F"),
        (
            "\u{FEFF}\u{FFFD}\u{FFFE}\u{FFFF}",
            "\\uFEFF\u{FFFD}\\uFFFE\\uFFFF",
        ),
        (
            "\r~\u{D7FF}\u{E000}\u{1F600}\u{10FFFF}",
            "\\r~\u{D7FF}\u{E000}\u{1F600}\u{10FFFF}",
        ),
    ];
    for (value, body) in cases {
        assert_eq!(document(&[text(value)]), Ok(format!("\"{body}\"\n")));
    }
    for value in ["é\u{A0}", "\u{2027}", "\u{FFFD}", "\u{E000}", "\u{1F600}"] {
        assert_eq!(document(&[text(value)]), Ok(format!("{value}\n")));
    }
}

#[test]
fn block_scalars_keep_their_lines() {
    use Style::{Folded, Literal};
    let cases = [
        ("[165] strip", Literal, "a", "|-\n  a\n"),
        ("[165] clip", Literal, "a\n", "|\n  a\n"),
        ("[165], [168] keep", Literal, "a\n\n", "|+\n  a\n\n"),
        ("[166] no line", Literal, "", "|-\n"),
        ("[166], [168] only breaks", Literal, "\n\n", "|2+\n\n\n"),
        (
            "[170] inner lines",
            Literal,
            "a\n\n  b \n",
            "|\n  a\n\n    b \n",
        ),
        ("[163] a leading space", Literal, " a\n", "|2\n   a\n"),
        (
            "[163] after an empty line",
            Literal,
            "\n a",
            "|2-\n\n   a\n",
        ),
        (
            "[163] a tab is no indentation",
            Literal,
            "\ta",
            "|-\n  \ta\n",
        ),
        ("[176] one break", Folded, "a\nb\n", ">\n  a\n\n  b\n"),
        ("[176] two breaks", Folded, "a\n\nb", ">-\n  a\n\n\n  b\n"),
        (
            "[178] lines that begin with white space",
            Folded,
            "a\n b\n\n\tc\nd",
            ">-\n  a\n   b\n\n  \tc\n  d\n",
        ),
        (
            "[180] empty lines at the start",
            Folded,
            "\n\na\n\n",
            ">2+\n\n\n  a\n\n",
        ),
    ];
    for (source, style, value, expected) in cases {
        let events = [MAP, text("k"), scalar(NONE, value, style), MAP_END];
        assert_eq!(document(&events), Ok(format!("k: {expected}")), "{source}");
    }
}

/// The README states the choice: a literal for lines, quotes where a literal is
/// fragile, and always quotes in flow.
#[test]
fn text_with_line_breaks_is_literal_or_quoted() {
    for (value, item) in [
        ("a\nb", "|-\n  a\n  b"),
        ("a\n  c\n", "|\n  a\n    c"),
        ("a\n ", r#""a\n ""#),
        ("a\n\u{2028}", r#""a\n\L""#),
    ] {
        assert_eq!(
            document(&[SEQ, text(value), SEQ_END]),
            Ok(format!("- {item}\n"))
        );
    }
    assert_eq!(
        document(&[FLOW_SEQ, text("a\nb"), SEQ_END]).as_deref(),
        Ok("[\"a\\nb\"]\n")
    );
    // At the root the indicator 2 promises one space: 207, 199 and 170.
    for (value, expected) in [
        ("a\nb\n", "|\n  a\n  b\n"),
        ("\na", "|-\n\n  a\n"),
        ("  a\nb\n", "\"  a\\nb\\n\"\n"),
    ] {
        assert_eq!(document(&[text(value)]).as_deref(), Ok(expected));
    }
}

/// Folding of flow scalars: [73], [74], [125] and [135].
#[test]
fn named_flow_styles_fold_their_lines() {
    use Style::{Plain, SingleQuoted};
    for (style, value, expected) in [
        (Plain, "a\nb", "a\n\n    b"),
        (Plain, "a\n\nb", "a\n\n\n    b"),
        (SingleQuoted, "\na'\n", "'\n\n    a''\n\n    '"),
        (SingleQuoted, "#\n#", "'#\n\n    #'"),
    ] {
        let events = [SEQ, SEQ, scalar(NONE, value, style), SEQ_END, SEQ_END];
        assert_eq!(document(&events), Ok(format!("- - {expected}\n")));
    }
}

/// A named style is refused where it cannot spell the value, and the value is accepted
/// with the change that the source asks for.
#[test]
fn a_named_style_is_never_replaced() {
    use Style::{Folded, Literal, Plain, SingleQuoted};
    let block = |style, value: &str| document(&[SEQ, scalar(NONE, value, style), SEQ_END]);
    let flow = |style, value: &str| document(&[FLOW_SEQ, scalar(NONE, value, style), SEQ_END]);
    let root = |style, value: &str| document(&[scalar(NONE, value, style)]);
    let kind = |result: Result<String, thin_rust_yaml::Error>| result.map_err(|error| error.kind);
    for (source, refused, accepted) in [
        ("[126]", block(Plain, "- a"), block(Plain, "-a")),
        ("[130]", block(Plain, "a: b"), block(Plain, "a:b")),
        ("[129]", flow(Plain, "a,b"), block(Plain, "a,b")),
        ("[139] no empty item", flow(Plain, ""), block(Plain, "")),
        ("[206]", root(Plain, "--- a"), block(Plain, "--- a")),
        ("[132]", block(Plain, "a\n#b"), block(Plain, "a\nb#")),
        ("[131]", block(Plain, "a\n"), block(SingleQuoted, "a\n")),
        (
            "[1]",
            block(SingleQuoted, "\u{7}"),
            block(SingleQuoted, "\u{85}"),
        ),
        (
            "[73]",
            block(SingleQuoted, "a \nb"),
            block(SingleQuoted, "a\nb"),
        ),
        (
            "[73]",
            block(SingleQuoted, "a\n\tb"),
            block(Literal, "a\n\tb"),
        ),
        ("[1]", block(Literal, "a\rb"), block(Literal, "a\tb")),
        ("[157]", flow(Literal, "a"), block(Literal, "a")),
        ("README", root(Literal, " a"), root(Literal, "a")),
        ("README", root(Folded, "\n a"), block(Folded, "\n a")),
    ] {
        assert_eq!(kind(refused), Err(Kind::Style), "{source}");
        assert!(accepted.is_ok(), "{source}");
    }
}
