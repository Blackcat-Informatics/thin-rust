// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Every syntax form and every refusal of the syntax table in the README.
//!
//! Source of the expected answers: each range and offset is worked out by hand
//! from the rule in the README that the case names. The properties of single
//! characters are those of the Unicode 16.0.0 data files that the inventory of
//! the crate records.

#![forbid(unsafe_code)]

use thin_rust_regex::tree::{Condition, Form};
use thin_rust_regex::{Error, Match, Parser, Regex, RegexBuilder, escape, escape_into};

type Case = (&'static str, &'static str, Option<(usize, usize)>);

#[expect(clippy::expect_used, reason = "a refused pattern fails the test")]
fn check(cases: &[Case]) {
    for &(pattern, text, expected) in cases {
        let regex = Regex::new(pattern).expect(pattern);
        let found = regex.find(text).map(|m| (m.start(), m.end()));
        assert_eq!(found, expected, "/{pattern}/ on {text:?}");
        assert_eq!(
            regex.is_match(text),
            expected.is_some(),
            "/{pattern}/ on {text:?}"
        );
    }
}

#[test]
fn single_characters_and_escapes() {
    check(&[
        ("", "ab", Some((0, 0))),
        ("b", "abc", Some((1, 2))),
        ("é漢", "aé漢", Some((1, 6))),
        ("]}-,", "a]}-,", Some((1, 5))),
        (".", "\né", Some((1, 3))),
        (".", "\n", None),
        (".", "\r", Some((0, 1))),
        (r"\a\f\t\n\r\v", "\x07\x0c\t\n\r\x0b", Some((0, 6))),
        (r"\x41\u00e9\U0001f350", "Aé🍐", Some((0, 7))),
        (r"\x{41}\u{e9}\U{1F350}", "Aé🍐", Some((0, 7))),
        (r"\x{0000000041}", "A", Some((0, 1))),
        (r"\.\*\[\]\/\!\ ", ".*[]/! ", Some((0, 7))),
    ]);
}

#[test]
fn repetitions_and_alternatives() {
    check(&[
        ("a*", "aab", Some((0, 2))),
        ("a*", "b", Some((0, 0))),
        ("a+", "baa", Some((1, 3))),
        ("a?", "aa", Some((0, 1))),
        ("a{2}", "aaa", Some((0, 2))),
        ("a{2,}", "aaaa", Some((0, 4))),
        ("a{2,3}", "aaaa", Some((0, 3))),
        ("a{0}b", "ab", Some((1, 2))),
        ("a*?b", "aab", Some((0, 3))),
        ("a+?", "aa", Some((0, 1))),
        ("a??", "a", Some((0, 0))),
        ("a{2}?", "aaa", Some((0, 2))),
        ("a{2,}?", "aaaa", Some((0, 2))),
        ("a{2,3}?", "aaaa", Some((0, 2))),
        ("ab|cd", "xcd", Some((1, 3))),
        ("a|ab", "ab", Some((0, 1))),
        ("|a", "a", Some((0, 0))),
        ("a||b", "b", Some((0, 0))),
        ("(?:a|b)c", "abc", Some((1, 3))),
        ("()", "a", Some((0, 0))),
    ]);
}

#[test]
fn conditions_test_a_position() {
    check(&[
        ("^b", "ab", None),
        (r"\Aa", "a", Some((0, 1))),
        ("a$", "a\n", None),
        (r"a\z", "ba", Some((1, 2))),
        ("(?m)^b$", "a\nb\nc", Some((2, 3))),
        ("(?m)^b", "a\rb", None),
        ("(?mR)^b$", "a\rb\r\nc", Some((2, 3))),
        ("(?mR)a$", "a\r\n", Some((0, 1))),
        // No line starts or ends between CR and LF.
        ("(?mR)\r$", "\r\n", None),
        ("(?mR)^\n", "\r\n", None),
        (r"\bb", "ab b", Some((3, 4))),
        (r"\Bb", "b ab", Some((3, 4))),
        (r"\<b", "ab b", Some((3, 4))),
        (r"a\>", "ab a", Some((3, 4))),
        (r"\b{start}b", "ab b", Some((3, 4))),
        (r"a\b{end}", "ab a", Some((3, 4))),
        (r"\b{start-half}!", "a!!", Some((2, 3))),
        (r"!\b{end-half}", "!a!", Some((2, 3))),
        (r"é\b", "éa é", Some((4, 6))),
        (r"(?-u:\b)a", "éa", Some((2, 3))),
        (r"(?-u:\B)a", "éa ba", Some((5, 6))),
        (r"(?-u:\<)a", "éa", Some((2, 3))),
        (r"a(?-u:\>)", "aé", Some((0, 1))),
        (r"(?-u:\b{start-half})é", "aéé", Some((3, 5))),
        (r"é(?-u:\b{end-half})", "éaé", Some((3, 5))),
        (r"^{2}a", "a", Some((0, 1))),
    ]);
}

#[test]
fn modes_change_what_follows_in_their_group() {
    check(&[
        ("(?i)straSSe", "STRASSE", Some((0, 7))),
        ("(?i)k", "\u{212a}", Some((0, 3))),
        ("(?i-u)k", "\u{212a}", None),
        ("(?i:a)b", "Ab", Some((0, 2))),
        ("(?i:a)b", "AB", None),
        ("((?i)a)b", "AB", None),
        ("(?i)a(?-i)b", "Ab", Some((0, 2))),
        ("(?s).", "\n", Some((0, 1))),
        ("(?R).", "\r\na", Some((2, 3))),
        ("(?U)a+", "aa", Some((0, 1))),
        ("(?U)a+?", "aa", Some((0, 2))),
        ("(?x) a b # note\n c", "abc", Some((0, 3))),
        (r"(?x) a\ b \# [ c ]", "a b#c", Some((0, 5))),
        ("(?x) a { 1 , 2 } ?", "aa", Some((0, 1))),
        (r"(?-u)\d\w\s", "٣ 3a ", Some((3, 6))),
        ("(?-u)é", "é", Some((0, 2))),
        ("(?is-mx:A.)", "a\n", Some((0, 2))),
    ]);
    let mut builder = RegexBuilder::new("^a.$");
    builder
        .case_insensitive(true)
        .multi_line(true)
        .dot_matches_new_line(true);
    assert!(builder.build().unwrap().is_match("x\nA\n"));
    assert!(!Regex::new("^a.$").unwrap().is_match("x\nA\n"));
}

#[test]
fn sets_and_their_operators() {
    check(&[
        ("[abc]", "xc", Some((1, 2))),
        ("[^abc]", "ax", Some((1, 2))),
        ("[a-cx]+", "zabcx", Some((1, 5))),
        ("[]a]+", "a]", Some((0, 2))),
        ("[^]a]", "]ab", Some((2, 3))),
        ("[-a]+", "a-", Some((0, 2))),
        ("[a-]+", "a-", Some((0, 2))),
        ("[a-c-e]+", "d-be", Some((1, 4))),
        (r"[\d-z]+", "a1-z", Some((1, 4))),
        ("[a-[x]]+", "ba-x", Some((1, 4))),
        ("[&&a]+", "b&a", Some((1, 3))),
        ("[^&&a]+", "&ab", Some((2, 3))),
        ("[&&&a]+", "&a", None),
        ("[---a]+", "a-", Some((1, 2))),
        ("[a&&&&a&]+", "&a", Some((1, 2))),
        ("[a^]+", "^a", Some((0, 2))),
        (r"[\]\-\\]+", r"a]-\", Some((1, 4))),
        (r"[\x41-\x{43}\n]+", "ABC\n", Some((0, 4))),
        (r"[\d\s]+", "a1 2", Some((1, 4))),
        (r"[^\w]", "a_!", Some((2, 3))),
        (r"[\p{Lu}\P{L}]+", "aB1", Some((1, 3))),
        ("[a[bc]d]+", "xabcd", Some((1, 5))),
        ("[[^a]&&[a-c]]+", "abc", Some((1, 3))),
        ("[a-f&&c-z]+", "abcdefg", Some((2, 6))),
        ("[a-f--b-e]+", "bafa", Some((1, 4))),
        ("[a-c~~b-d]+", "bad", Some((1, 3))),
        ("[^a-c&&b-d]", "bca", Some((2, 3))),
        // Operators take the set so far on their left.
        ("[a-f&&b-e--c]+", "cbde", Some((1, 4))),
        ("(?i)[a-c&&B]", "b", Some((0, 1))),
        (r"[^\s\S]", "a", None),
    ]);
    for (name, inside, outside) in [
        ("alnum", "azAZ09", "_ "),
        ("alpha", "azAZ", "09é"),
        ("ascii", "\0\x7f", "é"),
        ("blank", "\t ", "\n"),
        ("cntrl", "\0\x1f\x7f", " "),
        ("digit", "09", "a٣"),
        ("graph", "!~", " \x7f"),
        ("lower", "az", "A"),
        ("print", " ~", "\n"),
        ("punct", "!/:@[`{~", "a0 "),
        ("space", "\t\n\x0b\x0c\r ", "\u{a0}"),
        ("upper", "AZ", "a"),
        ("word", "azAZ09_", "-"),
        ("xdigit", "09afAF", "gG"),
    ] {
        let named = Regex::new(&format!("^[[:{name}:]]$")).unwrap();
        let negated = Regex::new(&format!("^[[:^{name}:]]$")).unwrap();
        for (text, expected) in [(inside, true), (outside, false)] {
            for c in text.chars() {
                let mut buffer = [0; 4];
                let one = c.encode_utf8(&mut buffer);
                assert_eq!(named.is_match(one), expected, "{name} {c:?}");
                assert_eq!(negated.is_match(one), !expected, "^{name} {c:?}");
            }
        }
    }
}

#[test]
fn shorthands_and_properties_follow_unicode() {
    check(&[
        (r"\d", "a٣", Some((1, 3))),
        (r"\D", "٣a", Some((2, 3))),
        (r"\w+", "-é_३\u{301}-", Some((1, 9))),
        (r"\W", "é-", Some((2, 3))),
        (r"\s", "a\u{a0}", Some((1, 3))),
        (r"\S", " a", Some((1, 2))),
        (r"\pL", "1é", Some((1, 3))),
        (r"\PL", "é1", Some((2, 3))),
        (r"\p{Lu}", "aÉ", Some((1, 3))),
        (r"\p{gc=Uppercase_Letter}", "aÉ", Some((1, 3))),
        (r"\p{LC}", "漢a", Some((3, 4))),
        (r"\p{Greek}", "aλ", Some((1, 3))),
        (r"\p{Script=Greek}", "aλ", Some((1, 3))),
        (r"\p{scx:Hira}", "ー", Some((0, 3))),
        (r"\p{White_Space}", "a ", Some((1, 2))),
        (r"\p{is_alphabetic}", "1a", Some((1, 2))),
        (r"\p{age=3.0}", "aA", Some((0, 1))),
        (r"\p{gcb=CR}", "\n\r", Some((1, 2))),
        (r"\p{wb=Numeric}", "a1", Some((1, 2))),
        (r"\p{sb=ATerm}", "a.", Some((1, 2))),
        (r"\p{Any}\p{ASCII}\p{Assigned}", "éaé", Some((0, 5))),
        (r"\p{Cs}", "a", None),
        (r"(?i)\p{Lu}", "a", Some((0, 1))),
        // The complement is taken after the folding.
        (r"(?i)\P{Lu}", "a", None),
    ]);
}

#[test]
fn groups_are_numbered_and_named_in_the_order_of_their_parentheses() {
    let regex = Regex::new("(?P<all>(a)(?:b)(?<last_1>c(d)?))").unwrap();
    assert_eq!(regex.captures_len(), 5);
    assert!(
        regex
            .capture_names()
            .eq([None, Some("all"), None, Some("last_1"), None])
    );
    let found = regex.captures("xabc").unwrap();
    let ranges: Vec<_> = (0..6).map(|n| found.get(n).map(Match::range)).collect();
    assert_eq!(
        ranges,
        [Some(1..4), Some(1..4), Some(1..2), Some(3..4), None, None]
    );
    assert_eq!(found.name("last_1").unwrap().as_str(), "c");
    assert!(found.name("none").is_none());
    assert!(Regex::new("(?<_é.1[0]>a)").is_ok());
}

/// Offsets count bytes. `é` shows that a refusal behind it is not counted in
/// characters.
#[test]
fn every_refusal_names_its_reason_and_offset() {
    let deep = "(".repeat(251);
    let nested = "[a".repeat(251);
    for (pattern, offset, reason) in [
        (deep.as_str(), 250, "group nesting exceeds 250"),
        (nested.as_str(), 500, "character class nesting exceeds 250"),
        ("é(a", 2, "group is missing its closing parenthesis"),
        ("a(b(c)", 1, "group is missing its closing parenthesis"),
        ("éa)", 3, "unexpected closing parenthesis"),
        ("é*+", 3, "nested quantifier requires a group"),
        ("a{2}{3}", 4, "nested quantifier requires a group"),
        ("*a", 0, "repetition has no operand"),
        ("a|+", 2, "repetition has no operand"),
        ("(?)", 0, "empty mode specification"),
        ("(?i-)", 0, "empty mode specification"),
        ("(?i-:a)", 0, "empty mode specification"),
        ("(?i", 0, "unclosed mode group"),
        ("(?=a)", 2, "unknown or duplicate mode"),
        ("(?ii:a)", 3, "unknown or duplicate mode"),
        ("(?i-i:a)", 4, "unknown or duplicate mode"),
        ("(?<a", 3, "missing closing delimiter"),
        ("(?<>a)", 0, "invalid capture name"),
        ("(?<1>a)", 0, "invalid capture name"),
        ("(?<a>b)(?P<a>c)", 7, "duplicate capture name"),
        ("a{", 2, "expected a 32-bit repetition count"),
        ("a{,2}", 2, "expected a 32-bit repetition count"),
        ("a{4294967296}", 2, "expected a 32-bit repetition count"),
        ("a{3,2}", 1, "invalid repetition range"),
        ("a{2x", 1, "invalid repetition range"),
        ("(?-u).", 5, "byte dot can split UTF-8"),
        ("é\\", 2, "trailing backslash"),
        (r"é\1", 2, "unrecognized escape"),
        (r"\Z", 0, "unrecognized escape"),
        (r"(?-u)\W", 5, "negative byte escape can split UTF-8"),
        (r"(?-u)\pL", 5, "Unicode property requires Unicode mode"),
        (r"\p", 2, "missing Unicode category"),
        (r"a\p{None}", 1, "unknown Unicode property"),
        (r"\p{sc=None}", 0, "unknown Unicode property"),
        (r"\p{L", 3, "missing closing delimiter"),
        (r"\b{starts}", 0, "invalid word boundary"),
        (r"a\x4", 1, "incomplete hexadecimal escape"),
        (r"\x4g", 0, "invalid scalar escape"),
        (r"\x{}", 0, "invalid scalar escape"),
        (r"\u{d800}", 0, "invalid scalar escape"),
        (r"\U{110000}", 0, "invalid scalar escape"),
        (r"(?-u)\xff", 5, "invalid UTF-8 escape"),
        ("é[a", 2, "bracketed set is missing its closing bracket"),
        ("[a[b]", 0, "bracketed set is missing its closing bracket"),
        ("[a[b", 2, "bracketed set is missing its closing bracket"),
        ("[]", 0, "bracketed set is missing its closing bracket"),
        ("[a&&]", 0, "bracketed set is missing its closing bracket"),
        ("[a-", 3, "missing class member"),
        ("[c-a]", 1, "reversed character range"),
        (r"[a-\d]", 1, "class range needs a scalar endpoint"),
        (r"[a\b]", 2, "assertion in character class"),
        ("[[:alpha]", 3, "missing closing delimiter"),
        ("[[:alpha:x]", 9, "unclosed ASCII class"),
        ("[[:none:]]", 9, "unknown ASCII class"),
        ("(?-u)[^a]", 5, "byte class can split UTF-8"),
    ] {
        let error = Regex::new(pattern).expect_err(pattern);
        assert_eq!(error, Error::Syntax { offset, reason }, "/{pattern}/");
        assert_eq!(error.offset(), Some(offset));
    }
    let allowed = format!("{}{}", "(?:".repeat(250), ")".repeat(250));
    assert!(Regex::new(&allowed).is_ok());
    let allowed = format!("{}{}", "[a".repeat(250), "]".repeat(250));
    assert!(Regex::new(&allowed).is_ok());
}

/// The size of a program is refused with the limit, at build and before the
/// repetitions are written out.
#[test]
fn a_size_refusal_names_the_limit() {
    for pattern in ["a{1000}b?", "abcdefgh", r"^\w$"] {
        let error = RegexBuilder::new(pattern)
            .size_limit(4)
            .build()
            .unwrap_err();
        assert_eq!(error, Error::CompiledTooBig(4), "/{pattern}/");
        assert_eq!(error.offset(), None);
    }
    let nested = "((((a{99}){99}){99}){99}){99}";
    assert_eq!(
        Regex::new(nested).unwrap_err(),
        Error::CompiledTooBig(10 << 20)
    );
    // Each `\w` charges its ranges.
    let long = r"\w".repeat(6_000);
    assert_eq!(
        Regex::new(&long).unwrap_err(),
        Error::CompiledTooBig(32 << 20)
    );
}

/// The text matches as a whole and in its place, and no shorter or changed text
/// does.
#[test]
fn escaped_text_matches_exactly_the_original() {
    let ascii: String = (0..=0x7f_u8).map(char::from).collect();
    let mut texts: Vec<String> = ascii.chars().map(String::from).collect();
    texts.extend([
        ascii,
        String::from("a.b*c [x-y]{2,3} (?i) ^$ # & && -- ~~ \\d \\"),
        String::from("é漢🍐\u{301}\u{a0}\u{feff}"),
    ]);
    for text in &texts {
        let whole = Regex::new(&format!("^(?:{})$", escape(text))).unwrap();
        assert!(whole.is_match(text), "{text:?}");
        assert!(!whole.is_match(&format!("{text}{text}")), "{text:?}");
        assert!(!whole.is_match(""), "{text:?}");
        for c in ('\0'..='\u{ff}').map(String::from).filter(|c| c != text) {
            assert!(!whole.is_match(&c), "{text:?} on {c:?}");
        }
        let mut quoted = String::from("b");
        escape_into(text, &mut quoted);
        let inside = Regex::new(&quoted)
            .unwrap()
            .find(&format!("ab{text}c"))
            .unwrap()
            .range();
        assert_eq!(inside, 1..2 + text.len(), "{text:?}");
    }
}

/// The tree holds what the modes and escapes stand for.
#[test]
fn the_tree_is_resolved() {
    let term = Parser::default()
        .parse(r"(?m)^a(?<x>[b-d]|e)+?(?:f{0}|)$")
        .unwrap();
    assert_eq!((term.least_bytes(), term.most_bytes()), (2, None));
    assert!(term.has_conditions() && term.needs_context());
    let Form::Sequence(parts) = term.form() else {
        panic!("{term:?}");
    };
    assert!(matches!(
        parts[0].form(),
        Form::Assert(Condition::LfLineStart)
    ));
    assert!(matches!(parts[1].form(), Form::Text(text) if text == "a"));
    let Form::Repeat(repeat) = parts[2].form() else {
        panic!("{term:?}");
    };
    assert_eq!(
        (repeat.fewest, repeat.most, repeat.greedy),
        (1, None, false)
    );
    let Form::Group(group) = repeat.body.form() else {
        panic!("{term:?}");
    };
    assert_eq!((group.number, group.label.as_deref()), (1, Some("x")));
    let Form::Branches(branches) = group.body.form() else {
        panic!("{term:?}");
    };
    assert!(matches!(branches[0].form(), Form::Scalar(set) if set.ranges() == [(0x62, 0x64)]));
    let (regex, conditions) = RegexBuilder::new("a$")
        .build_with(thin_rust_regex::tree::Term::has_conditions)
        .unwrap();
    assert!(conditions && regex.is_match("a"));
}
