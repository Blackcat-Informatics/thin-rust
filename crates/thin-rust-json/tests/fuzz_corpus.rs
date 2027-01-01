// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The deterministic corpus of the fuzz target, run by the ordinary gate.

#![forbid(unsafe_code)]

pub mod fuzz_check;

use fuzz_check::check;
use thin_rust_json::{Limits, validate};

/// Checks the input, each of its prefixes and each of its bytes replaced by one that has
/// a meaning in JSON, by a control character or by a part of a UTF-8 sequence.
fn vary(input: &[u8]) {
    for (at, _) in input.iter().enumerate() {
        check(&input[..at]);
        for other in *b"{}[]:,\"\\/ -+.09eEu\n\0\x7f\x80\xc3\xed\xff" {
            let mut altered = input.to_vec();
            altered[at] = other;
            check(&altered);
        }
    }
    check(input);
}

#[test]
fn documents_their_prefixes_and_their_changes_are_read_or_refused() {
    for (input, accepted) in [
        (
            r#"{"a":[1,-0.5e+10,true,false,null],"b":{"\u0041":"\ud83d\udc08\n"},"\u00e9é":""}"#,
            true,
        ),
        (" [ 1 , [ ] , { } ] \r\n", true),
        ("-0", true),
        ("\u{feff}null", false),
    ] {
        let verdict = validate(input.as_bytes(), Limits::default());
        assert_eq!(verdict.is_ok(), accepted, "{input}: {verdict:?}");
        vary(input.as_bytes());
    }
}

#[test]
fn nesting_and_length_are_read_up_to_their_limits() {
    for depth in [31, 32, 33] {
        check(&[b"[".repeat(depth), b"]".repeat(depth)].concat());
    }
    for length in [(1 << 16) - 2, (1 << 16) - 1] {
        check(format!("\"{}\"", "a".repeat(length - 1)).as_bytes());
    }
    // One fault before the limit and none, in input that exceeds it.
    for start in ["]", "1"] {
        check(format!("{start}{}", " ".repeat(1 << 16)).as_bytes());
    }
    // An indented form above the output limit, and one below it.
    for depth in [1, 31] {
        let items = format!("1{}", ",1".repeat(1 << 14));
        check(format!("{}{items}{}", "[".repeat(depth), "]".repeat(depth)).as_bytes());
    }
}
