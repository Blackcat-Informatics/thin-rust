// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Structured inspection of command-line refusals.

#![forbid(unsafe_code)]

use std::ffi::OsString;

use thin_rust_args::{Arg, Kind, Meta, Outcome, Spec, parse_spec};
use thin_rust_error::{ErrorValue, ErrorVisitor, StructuredError};

const META: Meta = Meta {
    name: "tool",
    version: "1",
    about: "a test command",
};

fn spec() -> Spec {
    Spec {
        args: vec![Arg::new("mode", Kind::Value, "MODE", "the mode").long("mode")],
        groups: Vec::new(),
        subcommands: None,
    }
}

/// The code, named fields and list lengths of one visited value.
#[derive(Default)]
struct Capture<'error> {
    code: &'static str,
    fields: Vec<(&'static str, ErrorValue<'error>)>,
    lists: Vec<(&'static str, usize)>,
}

impl<'error> Capture<'error> {
    fn read(error: &'error dyn StructuredError) -> Self {
        let mut capture = Self::default();
        error.visit(&mut capture);
        capture
    }

    fn field(&self, name: &str) -> ErrorValue<'error> {
        self.fields
            .iter()
            .find(|(field, _)| *field == name)
            .map_or(ErrorValue::Absent, |(_, value)| *value)
    }

    fn child(&self, name: &str) -> Option<Self> {
        match self.field(name) {
            ErrorValue::Record(record) => Some(Self::read(record)),
            _ => None,
        }
    }
}

impl<'error> ErrorVisitor<'error> for Capture<'error> {
    fn variant(&mut self, code: &'static str) {
        self.code = code;
    }

    fn value(&mut self, name: Option<&'static str>, value: ErrorValue<'error>) {
        if let Some(name) = name {
            self.fields.push((name, value));
        }
    }

    fn begin_list(&mut self, name: Option<&'static str>, length: usize) {
        self.lists.push((name.unwrap_or(""), length));
    }

    fn end_list(&mut self) {}
    fn begin_record(&mut self, _: Option<&'static str>, _: &'static str) {}
    fn end_record(&mut self) {}
}

/// An unknown option is reported with its spelling as text data, its position and
/// command, and the usage text as a message; a declared option still parses.
#[test]
fn an_unknown_option_is_reported_with_its_spelling() {
    let Err(Outcome::Usage(refusal)) = parse_spec(&["--nope"].map(OsString::from), &META, &spec())
    else {
        panic!("an undeclared option must be refused");
    };
    let capture = Capture::read(&*refusal);
    assert_eq!(capture.code, "usage");
    assert!(matches!(capture.field("usage"), ErrorValue::Message(_)));
    assert!(matches!(capture.field("index"), ErrorValue::Unsigned(0)));
    assert!(matches!(capture.field("command"), ErrorValue::Text("tool")));
    let kind = capture.child("kind").expect("the kind is a record");
    assert_eq!(kind.code, "usage-unknown-argument");
    assert!(matches!(kind.field("argument"), ErrorValue::Text("--nope")));

    assert!(parse_spec(&["--mode", "fast"].map(OsString::from), &META, &spec()).is_ok());
}

/// A missing value reports its option and an empty list of legal values.
#[test]
fn a_missing_value_reports_the_option_and_its_legal_values() {
    let Err(Outcome::Usage(refusal)) = parse_spec(&["--mode"].map(OsString::from), &META, &spec())
    else {
        panic!("a value option without a value must be refused");
    };
    let kind = Capture::read(&*refusal)
        .child("kind")
        .expect("the kind is a record");
    assert_eq!(kind.code, "usage-missing-value");
    assert!(matches!(kind.field("option"), ErrorValue::Text(_)));
    assert_eq!(kind.lists, [("legal", 0)]);
}

/// A repetition reports where the option first appeared.
#[test]
fn a_repetition_reports_the_first_position() {
    let line = ["--mode=a", "--mode=b"].map(OsString::from);
    let Err(Outcome::Usage(refusal)) = parse_spec(&line, &META, &spec()) else {
        panic!("a repeated single-valued option must be refused");
    };
    let capture = Capture::read(&*refusal);
    assert!(matches!(capture.field("index"), ErrorValue::Unsigned(1)));
    let kind = capture.child("kind").expect("the kind is a record");
    assert_eq!(kind.code, "usage-repeated");
    assert!(matches!(kind.field("first"), ErrorValue::Unsigned(0)));
}

/// Each refusal reports the stable code of its kind.
#[test]
fn each_refusal_kind_reports_its_code() {
    let refuses = |_: &str| Err(String::from("refused"));
    let checked = Spec {
        args: vec![
            Arg::new("mode", Kind::Value, "MODE", "")
                .long("mode")
                .checked(refuses),
        ],
        groups: Vec::new(),
        subcommands: None,
    };
    let commands = Spec {
        args: Vec::new(),
        groups: Vec::new(),
        subcommands: Some(Vec::new()),
    };
    let faulty = Spec {
        args: vec![Arg::new("mode", Kind::Value, "MODE", "")],
        groups: Vec::new(),
        subcommands: None,
    };
    let cases = [
        (&checked, "--mode=x", "usage-invalid-value"),
        (&commands, "absent", "usage-unknown-subcommand"),
        (&faulty, "--mode=x", "usage-declaration"),
    ];
    for (declaration, token, code) in cases {
        let Err(Outcome::Usage(refusal)) = parse_spec(&[token.into()], &META, declaration) else {
            panic!("{token} must be refused");
        };
        let kind = Capture::read(&*refusal).child("kind");
        assert_eq!(kind.map(|kind| kind.code), Some(code));
    }
}

/// A text value that is not UTF-8 reports its own code.
#[cfg(unix)]
#[test]
fn a_value_that_is_not_utf8_reports_its_code() {
    use std::os::unix::ffi::OsStringExt;

    let line = ["--mode".into(), OsString::from_vec(vec![0xff])];
    let Err(Outcome::Usage(refusal)) = parse_spec(&line, &META, &spec()) else {
        panic!("a text value refuses bytes that are not UTF-8");
    };
    let kind = Capture::read(&*refusal).child("kind");
    assert_eq!(kind.map(|kind| kind.code), Some("usage-invalid-utf8"));
}
