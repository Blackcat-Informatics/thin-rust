// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use crate::{READ, error, read};
use thin_rust_error::{ErrorValue, ErrorVisitor, StructuredError};
use thin_rust_toml::{Kind, Limit, ReadError, ReadLimits, Reader};

fn refusal(input: &[u8]) -> Option<ReadError> {
    read(input, READ).1
}

/// An input and the offset of its fault.
const SYNTAX: &[(&[u8], usize)] = &[
    // Statements and keys.
    (b"a", 1),
    (b"a b = 1", 2),
    (b"a = 1 b = 2", 6),
    (b"= 1", 0),
    (b".a = 1", 0),
    (b"a. = 1", 3),
    (b"a..b = 1", 2),
    (b"\"\"\"k\"\"\" = 1", 2),
    (b"'''k''' = 1", 2),
    (b"\"k\n\" = 1", 2),
    (b"\"k = 1", 6),
    ("é = 1".as_bytes(), 0),
    (b"a\n= 1", 1),
    (b"a =\n1", 3),
    (b"a = ", 4),
    (b"a = # c", 4),
    (b"]", 0),
    // Headers.
    (b"[]", 1),
    (b"[a", 2),
    (b"[a.]", 3),
    (b"[a]]", 3),
    (b"[[a]", 4),
    (b"[[a] ]", 4),
    (b"[ [a]]", 2),
    (b"[a\n]", 2),
    (b"[a # c\n]", 3),
    (b"[a = 1]", 3),
    (b"[a] b = 1", 4),
    // Arrays and inline tables.
    (b"a = [", 5),
    (b"a = [1", 6),
    (b"a = [1 2]", 7),
    (b"a = [,]", 5),
    (b"a = [1,,2]", 7),
    (b"a = [1}", 6),
    (b"a = [] ]", 7),
    (b"a = [b = 1]", 5),
    (b"a = {", 5),
    (b"a = {,}", 5),
    (b"a = {b=1,,}", 9),
    (b"a = {b=1]", 8),
    (b"a = {b=1 c=2}", 9),
    (b"a = {b}", 6),
    (b"a = {b\n=1}", 6),
    (b"a = {b=\n1}", 7),
    (b"a = {1, 2}", 6),
    (b"a = 1,", 5),
    // Integers.
    (b"a = 01", 6),
    (b"a = -01", 6),
    (b"a = 0001", 8),
    (b"a = 00010", 8),
    (b"a = 0_1", 5),
    (b"a = _1", 4),
    (b"a = 1_", 6),
    (b"a = 1__2", 6),
    (b"a = +", 5),
    (b"a = +-1", 5),
    (b"a = +0x1", 6),
    (b"a = 0X1", 5),
    (b"a = 0x", 6),
    (b"a = 0x_1", 6),
    (b"a = 0xg", 6),
    (b"a = 0o8", 6),
    (b"a = 0b2", 6),
    (b"a = 0b1_", 8),
    // Floats and booleans.
    (b"a = .7", 4),
    (b"a = 7.", 6),
    (b"a = 7.\n", 6),
    (b"a = 3.e+20", 6),
    (b"a = 1._0", 6),
    (b"a = 1.0_", 8),
    (b"a = 1.5.2", 7),
    (b"a = 1e", 6),
    (b"a = 1e+", 7),
    (b"a = 1e1.0", 7),
    (b"a = 00.1", 6),
    (b"a = Inf", 4),
    (b"a = +nam", 7),
    (b"a = infinity", 7),
    (b"a = True", 4),
    (b"a = tru\n", 7),
    (b"a = falsey", 9),
    // Dates and times.
    (b"a = 2020-13-01", 10),
    (b"a = 1979-00-01", 10),
    (b"a = 1979-5-27", 9),
    (b"a = 1979-05-00", 13),
    (b"a = 1979-05-32", 13),
    (b"a = 2021-02-30", 12),
    (b"a = 2021-02-29", 13),
    (b"a = 2020-02-30", 12),
    (b"a = 1900-02-29", 13),
    (b"a = 2000-02-30", 12),
    (b"a = 2021-04-31", 13),
    (b"a = 1979-05", 11),
    (b"a = 1979-05-27T", 15),
    (b"a = 1979-05-27T24:00", 16),
    (b"a = 1979-05-27  07:00", 16),
    (b"a = 1979-05-27 0x", 16),
    (b"a = 1979-05-27T07:32+24:00", 22),
    (b"a = 1979-05-27T07:32+00:60", 24),
    (b"a = 1979-05-27T07:32ZZ", 21),
    (b"a = 1979-05-27T07:32 Z", 21),
    (b"a = 1979-05-27Z", 14),
    (b"a = 19790-05-27", 9),
    (b"a = 197-05-27", 7),
    (b"a = -1979-05-27", 9),
    (b"a = 24:00", 6),
    (b"a = 23:60", 7),
    (b"a = 07:3", 8),
    (b"a = 07:32:61", 11),
    (b"a = 07:32.5", 9),
    (b"a = 07:32:00.", 13),
    (b"a = 07:32Z", 9),
    (b"a = 7:32", 5),
    // Strings.
    (b"a = \"b", 6),
    (b"a = \"b\nc\"", 6),
    (b"a = \"b\r\nc\"", 6),
    (b"a = 'b\n'", 6),
    (b"a = 'b''", 7),
    (b"a = \"\x01\"", 5),
    (b"a = \"\x7f\"", 5),
    (b"a = '\x00'", 5),
    (b"a = \"\\q\"", 6),
    (b"a = \"\\N\"", 6),
    (b"a = \"\\ \"", 6),
    (b"a = \"\\\n\"", 6),
    (b"a = \"\\xg0\"", 7),
    (b"a = \"\\x4\"", 8),
    (b"a = \"\\u00\"", 9),
    (b"a = \"\\uD800\"", 8),
    (b"a = \"\\udbff\"", 8),
    (b"a = \"\\U00110000\"", 10),
    (b"a = \"\\U0000D800\"", 12),
    (b"a = \"\\U01000000\"", 8),
    (b"a = \"\"\"b", 8),
    (b"a = \"\"\"b\"\"", 10),
    (b"a = \"\"\"\\ x\"\"\"", 9),
    (b"a = \"\"\"\\ \"\"\"", 9),
    (b"a = \"\"\"b\rc\"\"\"", 9),
    (b"a = \"\"\"\rc\"\"\"", 8),
    (b"a = \"\"\"\x0b\"\"\"", 7),
    (b"a = '''b''''''", 13),
    (b"a = '''\r'''", 8),
    // Comments, newlines and characters.
    (b"# a\x07", 3),
    (b"# a\x7f", 3),
    (b"# a\r", 4),
    (b"\r", 1),
    (b"a = 1\r", 6),
    (b"\x0c", 0),
    (b"\xef\xbb\xbfa = 1", 0),
    (b"\xff", 0),
    (b"a = 1 # \xff", 8),
    (b"a = 1\xc0", 5),
    (b"a = \"\xe2\x82", 5),
    (b"a = \"b\xed\xa0\x80\"", 6),
];

/// Each fault on the first line, with the offset of the first character that no
/// document can have there. The column is one more, since all before is ASCII.
#[test]
fn syntax_fails_at_the_first_impossible_character() {
    for &(input, offset) in SYNTAX {
        let shown = String::from_utf8_lossy(input);
        let expected = error(Kind::Syntax, offset, 1, offset + 1);
        assert_eq!(refusal(input), Some(expected), "in {shown:?}");
    }
}

/// The place counts newlines of both forms and characters, not bytes.
#[test]
fn a_place_counts_lines_and_characters() {
    let cases: &[(&str, Kind, usize, usize, usize)] = &[
        // The key `é` takes two bytes and one column.
        ("\"é\" = x", Kind::Syntax, 7, 1, 7),
        ("\"é🐈\" = 1\n'é🐈' = 2", Kind::Conflict, 13, 2, 1),
        // The cat alone takes four bytes before the integer.
        ("'🐈' = 9223372036854775808", Kind::Range, 9, 1, 7),
        ("a = 1\r\nb = x", Kind::Syntax, 11, 2, 5),
        ("\r\n\n\r\n  é", Kind::Syntax, 7, 4, 3),
        ("a = \"\"\"\né\r\né\"\"\"x", Kind::Syntax, 17, 3, 5),
        ("a = [\n", Kind::Syntax, 6, 2, 1),
    ];
    for &(input, kind, offset, line, column) in cases {
        let expected = error(kind, offset, line, column);
        assert_eq!(refusal(input.as_bytes()), Some(expected), "in {input:?}");
    }
    // A limit can end inside a character, which then does not count.
    let limits = ReadLimits {
        scalar_bytes: 4,
        ..READ
    };
    let (_, found) = read("a = \"é🐈\"".as_bytes(), limits);
    let kind = crate::over(Limit::ScalarBytes, 5);
    assert_eq!(found, Some(error(kind, 8, 1, 7)));
}

/// The bounds of 64 bits hold in each base.
#[test]
fn an_integer_fits_64_bits() {
    let nines = "9".repeat(400);
    let zeros = format!("0x{}7fff_ffff_ffff_ffff", "0".repeat(400));
    let cases = [
        ("9223372036854775807", true),
        ("+9_223_372_036_854_775_807", true),
        ("-9223372036854775808", true),
        ("0o777777777777777777777", true),
        (&*format!("0b{}", "1".repeat(63)), true),
        (&*zeros, true),
        ("9223372036854775808", false),
        ("+9223372036854775808", false),
        ("-9223372036854775809", false),
        ("18446744073709551616", false),
        ("0x8000000000000000", false),
        ("0x1_0000_0000_0000_0000", false),
        ("0o1000000000000000000000", false),
        (&*format!("0b1{}", "0".repeat(63)), false),
        (&*nines, false),
    ];
    for (source, fits) in cases {
        let input = format!("a = {source}");
        let expected = (!fits).then(|| error(Kind::Range, 4, 1, 5));
        assert_eq!(refusal(input.as_bytes()), expected, "{source}");
    }
}

/// Each prefix of a document is complete at the listed lengths, and fails at its
/// end or at the character that it cuts everywhere else.
#[test]
fn a_prefix_is_complete_or_ends_too_early() {
    let cases: &[(&str, &[usize])] = &[
        ("a = 12", &[0, 5, 6]),
        ("[a]\n", &[0, 3, 4]),
        ("a = 2020-01-02 03:04", &[0, 5, 6, 7, 8, 14, 15, 20]),
        ("a = \"\\u00E9\"", &[0, 12]),
        ("a = \"\"\"b\"\"\"", &[0, 6, 11]),
        ("a = {b=[1,]}", &[0, 12]),
        ("# é\r\n", &[0, 1, 2, 4, 6]),
    ];
    for (document, complete) in cases {
        let mut found = Vec::new();
        for length in 0..=document.len() {
            let Some(error) = refusal(&document.as_bytes()[..length]) else {
                found.push(length);
                continue;
            };
            let end = (0..=length).rfind(|&at| document.is_char_boundary(at));
            assert_eq!(
                (error.kind, Some(error.offset)),
                (Kind::Syntax, end),
                "{length} bytes of {document:?}"
            );
        }
        assert_eq!(found, *complete, "in {document:?}");
    }
}

/// The structured fields and the message of a refusal, which are public.
#[test]
fn an_error_reports_its_fields() {
    #[derive(Default)]
    struct Fields(Vec<String>);
    impl<'e> ErrorVisitor<'e> for Fields {
        fn variant(&mut self, code: &'static str) {
            self.0.push(code.to_owned());
        }
        fn value(&mut self, name: Option<&'static str>, value: ErrorValue<'e>) {
            let value = match value {
                ErrorValue::Absent => "-".to_owned(),
                ErrorValue::Code(code) => code.to_owned(),
                ErrorValue::Unsigned(count) | ErrorValue::ByteCount(count) => count.to_string(),
                _ => "unexpected".to_owned(),
            };
            self.0.push(format!("{} {value}", name.unwrap_or("")));
        }
        fn begin_list(&mut self, _: Option<&'static str>, _: usize) {}
        fn end_list(&mut self) {}
        fn begin_record(&mut self, _: Option<&'static str>, _: &'static str) {}
        fn end_record(&mut self) {}
    }
    let fields = |error: &dyn StructuredError| {
        let mut fields = Fields::default();
        error.visit(&mut fields);
        fields.0.join(", ")
    };

    let limits = ReadLimits {
        input_bytes: 2,
        ..READ
    };
    let error = Reader::new(b"a = x", limits).next_event().unwrap_err();
    assert_eq!(
        fields(&error),
        "toml-read-limit, offset 2, line -, column -, limit input_bytes, attempted 5"
    );
    assert_eq!(
        error.to_string(),
        "TOML at byte 2: 5 is over the limit input_bytes"
    );
    let error = refusal(b"\na = x").unwrap();
    assert_eq!(
        fields(&error),
        "toml-read-syntax, offset 5, line 2, column 5, limit -, attempted -"
    );
    assert_eq!(
        error.to_string(),
        "TOML at byte 5, line 2, column 5: invalid syntax"
    );
    let error = crate::write(&[thin_rust_toml::Event::HeaderEnd], crate::WRITE)
        .1
        .unwrap_err();
    assert_eq!(
        fields(&error),
        "toml-write-syntax, index 0, limit -, attempted -"
    );
    assert_eq!(error.to_string(), "TOML event 0: invalid syntax");
}
