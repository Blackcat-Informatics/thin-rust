// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Parse a repeated option and literal operands, then observe a typed refusal.

#![forbid(unsafe_code)]

use std::ffi::OsString;

use thin_rust_args::{Arg, Kind, Meta, Outcome, Spec, UsageKind, ValueChoice};

#[derive(Clone, Copy)]
enum Order {
    Rising,
    Falling,
}

impl ValueChoice for Order {
    const NAMES: &'static [&'static str] = &["rising", "falling"];

    fn from_choice(raw: &str) -> Option<Self> {
        let position = Self::NAMES.iter().position(|name| *name == raw)?;
        [Self::Rising, Self::Falling].get(position).copied()
    }
}

fn tokens(line: &[&str]) -> Vec<OsString> {
    line.iter().map(OsString::from).collect()
}

fn main() {
    let meta = Meta {
        name: "arrange",
        version: "0.1.0",
        about: "Arrange lines by key.",
    };
    let declaration = Spec {
        args: vec![
            Arg::new("key", Kind::Multiple, "FIELD", "A field to compare.").long("key"),
            Arg::new("order", Kind::Value, "ORDER", "The direction.")
                .long("order")
                .short('o')
                .choice::<Order>(),
            Arg::new("file", Kind::Positional, "FILE", "An input.")
                .binary()
                .many(),
        ],
        groups: Vec::new(),
        subcommands: None,
    };

    let line = tokens(&["--key=a", "--key", "b", "-o", "falling", "--", "-o", "--"]);
    let Ok(prepared) = declaration.prepare() else {
        unreachable!("valid declaration")
    };
    let Ok(parsed) = prepared.parse(&line, &meta) else {
        unreachable!("the line is accepted")
    };
    let found = &parsed.matches;
    assert_eq!(
        found.strings("key"),
        Ok(vec!["a".to_owned(), "b".to_owned()])
    );
    assert!(matches!(
        found.choice::<Order>("order"),
        Ok(Some(Order::Falling))
    ));
    assert_eq!(found.paths_iter("file").count(), 2);

    let mut workspace = prepared.workspace();
    for _ in 0..2 {
        let Ok(view) = workspace.parse(&line, &meta) else {
            unreachable!("the workspace accepts the same line")
        };
        assert_eq!(view.occurrences().len(), 5);
        assert!(
            view.occurrences()
                .next()
                .is_some_and(|key| key.value.as_deref() == Some(std::ffi::OsStr::new("a")))
        );
    }
    let line = tokens(&["--key", "a", "--order=sideways"]);
    let Err(Outcome::Usage(borrowed)) = prepared.parse_borrowed(&line, &meta) else {
        unreachable!("an undeclared order is refused")
    };
    let Err(Outcome::Usage(refusal)) = workspace.parse(&line, &meta) else {
        unreachable!("an undeclared order is refused")
    };
    assert_eq!(refusal.to_string(), borrowed.to_string());
    assert_eq!(refusal.index, Some(2));
    assert!(matches!(
        &refusal.kind,
        UsageKind::InvalidValue { legal, .. } if legal == &["rising", "falling"]
    ));
}
