// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Dispatch on names hashed at compile time, and tell two sequences of texts
//! apart with a separator.

#![forbid(unsafe_code)]

use thin_rust_fnv::{BASIS, fnv1a64, fold};

const START: u64 = fnv1a64(b"start");
const STOP: u64 = fnv1a64(b"stop");

/// The number of a command, or none for a name that is not one. The compiler
/// warns of a repeated arm, which two names with one hash would be.
fn command(name: &str) -> Option<u8> {
    let (number, known) = match fnv1a64(name.as_bytes()) {
        START => (1, "start"),
        STOP => (2, "stop"),
        _ => return None,
    };
    // Another text can have the same hash.
    (name == known).then_some(number)
}

/// The hash of a sequence, with a byte after each text that no text in UTF-8
/// contains.
fn sequence(texts: &[&str]) -> u64 {
    texts.iter().fold(BASIS, |state, text| {
        fold(fold(state, text.as_bytes()), &[0xff])
    })
}

fn main() {
    // A published value.
    assert_eq!(fnv1a64(b"foobar"), 0x8594_4171_f739_67e8);

    let mut out = [0];
    let names: &[&[u8]] = &[b"start", b"stop"];
    assert!(thin_rust_fnv::fold_many(BASIS, names, &mut out).is_err());
    assert_eq!(out, [0]);

    assert_eq!(command("start"), Some(1));
    assert_eq!(command("stop"), Some(2));
    assert_eq!(command("restart"), None);

    assert_eq!(fold(fnv1a64(b"ab"), b"c"), fold(fnv1a64(b"a"), b"bc"));
    assert_ne!(sequence(&["ab", "c"]), sequence(&["a", "bc"]));
}
