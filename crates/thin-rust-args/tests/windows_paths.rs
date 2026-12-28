// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Windows wide-unit paths pass through the parser unchanged.

#![forbid(unsafe_code)]
#![cfg(windows)]

mod parcel_spec;

use std::ffi::OsString;
use std::os::windows::ffi::{OsStrExt, OsStringExt};

use parcel_spec::{META, spec};
use thin_rust_args::{Outcome, UsageKind, parse_spec};

fn wide(text: &OsString) -> Vec<u16> {
    text.encode_wide().collect()
}

#[test]
fn a_path_with_an_unpaired_surrogate_keeps_its_units() {
    let units = [0x0061, 0xd800, 0x0062];
    let path = OsString::from_wide(&units);
    let spaced = OsString::from("-my file");
    let line = ["pack".into(), "--".into(), path, spaced.clone()];
    let parsed = parse_spec(&line, &META, &spec()).expect("a path takes any units");
    let paths = parsed.subcommand().expect("pack").matches.paths("path");
    assert_eq!(wide(&paths[0].clone().into_os_string()), units);
    assert_eq!(paths[1].as_os_str(), spaced.as_os_str());
}

#[test]
fn a_text_value_refuses_an_unpaired_surrogate() {
    let value = OsString::from_wide(&[0x0061, 0xd800, 0x0062]);
    let line = ["pack".into(), "--tag".into(), value];
    let Err(Outcome::Usage(refusal)) = parse_spec(&line, &META, &spec()) else {
        panic!("a text value refuses an unpaired surrogate");
    };
    assert!(matches!(refusal.kind, UsageKind::InvalidUtf8 { .. }));
    assert_eq!(refusal.index, Some(2));
}

#[test]
fn an_attached_text_value_refuses_an_unpaired_surrogate() {
    let mut units: Vec<u16> = "--tag=a".encode_utf16().collect();
    units.push(0xd800);
    let line = ["pack".into(), OsString::from_wide(&units)];
    let Err(Outcome::Usage(refusal)) = parse_spec(&line, &META, &spec()) else {
        panic!("a text value refuses an unpaired surrogate");
    };
    assert!(matches!(refusal.kind, UsageKind::InvalidUtf8 { .. }));
    assert_eq!(refusal.index, Some(1));
}

#[test]
fn an_attached_native_value_preserves_each_wide_unit_after_the_first_equals() {
    use thin_rust_args::{Arg, Kind, Spec};
    let declaration = Spec {
        args: vec![
            Arg::new("file", Kind::Value, "PATH", "")
                .long("file")
                .binary(),
        ],
        ..Spec::default()
    };
    let prepared = declaration.prepare().expect("valid path option");
    let value = [0xd800, 0x003d, 0x0062];
    let units: Vec<_> = "--file=".encode_utf16().chain(value).collect();
    let line = [OsString::from_wide(&units)];
    let tree = prepared.parse_borrowed(&line, &META).expect("native path");
    let Some(std::borrow::Cow::Owned(path)) = &tree.occurrences[0].value else {
        panic!("a non-Unicode attached value needs owned storage")
    };
    assert_eq!(wide(path), value);
    let mut workspace = prepared.workspace();
    let view = workspace.parse(&line, &META).expect("native path");
    let file = view.occurrences().next().expect("file option");
    assert_eq!(file.value.as_deref(), Some(path.as_os_str()));
}
