// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use crate::{WRITE, accepted, round_trip, write};
use thin_rust_toml::Event::{
    ArrayEnd, ArrayStart, ArrayTableHeader, Comment, HeaderEnd, InlineTableEnd, InlineTableStart,
    KeyValue, TableHeader,
};
use thin_rust_toml::{Event, Form, Kind, ScalarKind, WriteError, push_key, push_string};

const fn key(form: Form, source: &str) -> Event<'_> {
    Event::KeySegment { form, source }
}

const fn scalar(kind: ScalarKind, source: &str) -> Event<'_> {
    Event::Scalar { kind, source }
}

const A: Event<'_> = key(Form::Bare, "a");
const ONE: Event<'_> = scalar(ScalarKind::Integer, "1");

/// The events of the first document give the second one, byte for byte.
#[test]
fn the_layout_is_fixed_by_the_events() {
    let cases = [
        ("", ""),
        ("a=[1,2,]", "a = [1, 2]\n"),
        ("a={b=1,c.d=2}", "a = { b = 1, c.d = 2 }\n"),
        ("a={}", "a = {}\n"),
        ("[ a . \"b\" ]", "[a.\"b\"]\n"),
        ("a=[1 # c\n,2]", "a = [1, # c\n2]\n"),
        ("a=[1, # c\n2]", "a = [1, # c\n2]\n"),
        // Between statements a comment has its line.
        (
            "  # b  \n\n[[a]]# c\nb=1# d",
            "# b  \n[[a]]\n# c\nb = 1\n# d\n",
        ),
        // The first of several comments writes the comma for all of them.
        (
            "a=[# b\n# c\n1# d\n# e\n,# f\n2# g\n]",
            "a = [ # b\n# c\n1, # d\n# e\n# f\n2, # g\n]\n",
        ),
        (
            "a={# b\nb=1# c\n# d\n,c=2}",
            "a = { # b\nb = 1, # c\n# d\nc = 2 }\n",
        ),
        ("a={b=1# c\n}", "a = { b = 1, # c\n}\n"),
        ("a={# c\n}", "a = { # c\n}\n"),
        ("a=[# c\n]", "a = [ # c\n]\n"),
        // A comment counts in its own container alone.
        (
            "a=[[1# c\n],{b=[# d\n]},2]",
            "a = [[1, # c\n], { b = [ # d\n] }, 2]\n",
        ),
        ("a=[[],[[]],{},{b={}}]", "a = [[], [[]], {}, { b = {} }]\n"),
        // A value keeps its own bytes, also a newline at its end.
        (
            "a=[\"\"\"\r\nb\n\"\"\",'''c\n''']",
            "a = [\"\"\"\r\nb\n\"\"\", '''c\n''']\n",
        ),
        ("a={b='''c\n'''}", "a = { b = '''c\n''' }\n"),
    ];
    for (input, expected) in cases {
        assert_eq!(round_trip(input), expected, "from {input:?}");
    }
}

/// An event out of its order is refused at its index, and so is an end inside a
/// statement.
#[test]
fn events_out_of_order_are_refused() {
    let note = Comment("#");
    let cases: &[(&[Event<'_>], Kind, u64)] = &[
        (&[A], Kind::Syntax, 0),
        (&[ONE], Kind::Syntax, 0),
        (&[HeaderEnd], Kind::Syntax, 0),
        (&[ArrayStart], Kind::Syntax, 0),
        (&[ArrayEnd], Kind::Syntax, 0),
        (&[InlineTableEnd], Kind::Syntax, 0),
        (&[note, A], Kind::Syntax, 1),
        // A key needs a segment.
        (&[TableHeader, HeaderEnd], Kind::Syntax, 1),
        (&[ArrayTableHeader, HeaderEnd], Kind::Syntax, 1),
        (&[KeyValue, ONE], Kind::Syntax, 1),
        (&[KeyValue, InlineTableStart], Kind::Syntax, 1),
        (&[KeyValue, A, ONE, KeyValue, ONE], Kind::Syntax, 4),
        // Nothing else stands in a header or before a value.
        (&[TableHeader, note], Kind::Syntax, 1),
        (&[TableHeader, A, note], Kind::Syntax, 2),
        (&[TableHeader, A, ONE], Kind::Syntax, 2),
        (&[TableHeader, A, TableHeader], Kind::Syntax, 2),
        (&[KeyValue, A, note], Kind::Syntax, 2),
        (&[KeyValue, A, HeaderEnd], Kind::Syntax, 2),
        (&[KeyValue, A, KeyValue], Kind::Syntax, 2),
        (&[KeyValue, A, ArrayEnd], Kind::Syntax, 2),
        (&[KeyValue, A, ONE, ONE], Kind::Syntax, 3),
        // A container takes its own parts and its own end.
        (&[KeyValue, A, ArrayStart, KeyValue], Kind::Syntax, 3),
        (&[KeyValue, A, ArrayStart, A], Kind::Syntax, 3),
        (&[KeyValue, A, ArrayStart, InlineTableEnd], Kind::Syntax, 3),
        (&[KeyValue, A, ArrayStart, TableHeader], Kind::Syntax, 3),
        (&[KeyValue, A, InlineTableStart, ONE], Kind::Syntax, 3),
        (&[KeyValue, A, InlineTableStart, ArrayEnd], Kind::Syntax, 3),
        (
            &[KeyValue, A, InlineTableStart, ArrayStart],
            Kind::Syntax,
            3,
        ),
        (
            &[KeyValue, A, ArrayStart, ArrayEnd, ArrayEnd],
            Kind::Syntax,
            4,
        ),
        // An end inside a statement.
        (&[TableHeader], Kind::Incomplete, 1),
        (&[TableHeader, A], Kind::Incomplete, 2),
        (&[KeyValue], Kind::Incomplete, 1),
        (&[KeyValue, A], Kind::Incomplete, 2),
        (&[KeyValue, A, ArrayStart], Kind::Incomplete, 3),
        (&[KeyValue, A, InlineTableStart, note], Kind::Incomplete, 4),
    ];
    for &(events, kind, index) in cases {
        let (_, result) = write(events, WRITE);
        assert_eq!(result, Err(WriteError { kind, index }), "{events:?}");
    }
    assert_eq!(write(&[], WRITE), (String::new(), Ok(())));
}

/// A text that is not one complete spelling of its form is refused.
#[test]
fn source_text_must_be_complete_and_of_its_form() {
    use ScalarKind::{
        BasicString, Boolean, Float, Integer, LiteralString, LocalDate, LocalDateTime, LocalTime,
        MultiLineBasicString, MultiLineLiteralString, OffsetDateTime,
    };
    let refused_at = |index| {
        Err(WriteError {
            kind: Kind::Syntax,
            index,
        })
    };
    for source in ["", "a", " # a", "# a\n", "# a\r", "#\u{7f}", "#\0"] {
        assert_eq!(
            write(&[Comment(source)], WRITE).1,
            refused_at(0),
            "{source:?}"
        );
    }
    for (form, source) in [
        (Form::Bare, ""),
        (Form::Bare, "a.b"),
        (Form::Bare, "a "),
        (Form::Bare, "é"),
        (Form::Bare, "'a'"),
        (Form::Basic, "a"),
        (Form::Basic, "'a'"),
        (Form::Basic, "\"a"),
        (Form::Basic, "\"a\"b"),
        (Form::Basic, "\"\"\"a\"\"\""),
        (Form::Basic, "\"\u{7f}\""),
        (Form::Literal, "\"a\""),
        (Form::Literal, "'a\n'"),
    ] {
        let events = [TableHeader, key(form, source)];
        assert_eq!(write(&events, WRITE).1, refused_at(1), "{source:?}");
    }
    for (kind, source) in [
        (Integer, ""),
        (Integer, "01"),
        (Integer, "1 "),
        (Integer, " 1"),
        (Integer, "1\n"),
        (Integer, "1,"),
        (Integer, "1.0"),
        (Integer, "0xg"),
        (Float, "1"),
        (Float, "1."),
        (Float, "Nan"),
        (Boolean, "truth"),
        (Boolean, "\"true\""),
        (LocalDate, "2020-01-01 "),
        (LocalDate, "2020-01-01T00:00"),
        (LocalDateTime, "2020-01-01"),
        (LocalDateTime, "2020-01-01 00:00Z"),
        (OffsetDateTime, "2020-01-01 00:00"),
        (LocalTime, "00:00Z"),
        (LocalTime, "24:00"),
        (BasicString, "a"),
        (BasicString, "\"\\q\""),
        (BasicString, "\"\"\"a\"\"\""),
        (BasicString, "\"a\" "),
        (MultiLineBasicString, "\"\""),
        (MultiLineBasicString, "\"\"\"a\"\"\"\"\"\""),
        (LiteralString, "'''a'''"),
        (MultiLineLiteralString, "'''a''"),
        (MultiLineLiteralString, "\"\"\"a\"\"\""),
    ] {
        let events = [KeyValue, A, scalar(kind, source)];
        assert_eq!(write(&events, WRITE).1, refused_at(2), "{source:?}");
    }
}

/// The spelling helpers escape what they must and nothing else, and the result
/// reads back as the text.
#[test]
fn plain_text_gets_a_spelling() {
    let cases = [
        ("", "\"\"", "\"\""),
        ("a", "\"a\"", "a"),
        ("-_09aZ", "\"-_09aZ\"", "-_09aZ"),
        ("a b", "\"a b\"", "\"a b\""),
        ("a.b", "\"a.b\"", "\"a.b\""),
        ("é🐈\u{80}", "\"é🐈\u{80}\"", "\"é🐈\u{80}\""),
        ("'\"\\/", "\"'\\\"\\\\/\"", "\"'\\\"\\\\/\""),
        (
            "\u{8}\t\n\u{c}\r",
            "\"\\b\\t\\n\\f\\r\"",
            "\"\\b\\t\\n\\f\\r\"",
        ),
        (
            "\0\u{7}\u{b}\u{1b}\u{1f}x\u{7f}\u{7f}y",
            "\"\\u0000\\u0007\\u000B\\u001B\\u001Fx\\u007F\\u007Fy\"",
            "\"\\u0000\\u0007\\u000B\\u001B\\u001Fx\\u007F\\u007Fy\"",
        ),
    ];
    for (text, string, name) in cases {
        let mut out = String::from("v = ");
        push_string(&mut out, text);
        assert_eq!(out, format!("v = {string}"));
        assert_eq!(accepted(&out)[2].text.as_deref(), Some(text));

        let mut out = String::new();
        let form = push_key(&mut out, text);
        assert_eq!(out, name);
        out.push_str(" = 1");
        let events = accepted(&out);
        assert_eq!(events[1].text.as_deref(), Some(text));
        assert_eq!(events[1].event, key(form, name));
    }
}
