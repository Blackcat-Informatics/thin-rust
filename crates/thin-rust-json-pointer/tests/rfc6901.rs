// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The examples of RFC 6901 section 5, the refusals of its grammar and the
//! round trip of each token.

#![forbid(unsafe_code)]

use thin_rust_json_pointer::{
    PointerError, Tokens, decode_token_to_slice, encode_pointer_pieces, encode_token_pieces,
    encode_token_to_slice, validate,
};

/// RFC 6901 section 5: each pointer with the names it refers to.
const EXAMPLES: [(&str, &[&str]); 12] = [
    ("", &[]),
    ("/foo", &["foo"]),
    ("/foo/0", &["foo", "0"]),
    ("/", &[""]),
    ("/a~1b", &["a/b"]),
    ("/c%d", &["c%d"]),
    ("/e^f", &["e^f"]),
    ("/g|h", &["g|h"]),
    ("/i\\j", &["i\\j"]),
    ("/k\"l", &["k\"l"]),
    ("/ ", &[" "]),
    ("/m~0n", &["m~n"]),
];

fn decoded(raw: &str) -> String {
    let mut out = vec![0; raw.len()];
    let Ok(written) = decode_token_to_slice(raw, &mut out) else {
        unreachable!("a token of an RFC example is valid")
    };
    let Ok(name) = core::str::from_utf8(&out[..written]) else {
        unreachable!("the RFC examples name UTF-8")
    };
    name.to_owned()
}

#[test]
fn the_rfc_examples_read_to_their_names_and_write_back() {
    for (pointer, names) in EXAMPLES {
        validate(pointer).expect("an RFC example is valid");
        let raw: Vec<&str> = Tokens::new(pointer).expect("valid").collect();
        let read: Vec<String> = raw.iter().map(|token| decoded(token)).collect();
        assert_eq!(read, names, "{pointer:?}");

        let mut rebuilt = String::new();
        encode_pointer_pieces::<core::convert::Infallible>(
            read.iter().map(String::as_str),
            |piece| {
                rebuilt.push_str(piece);
                Ok(())
            },
        )
        .expect("an infallible sink");
        assert_eq!(rebuilt, pointer, "{pointer:?} writes back");
    }
}

#[test]
fn an_escaped_tilde_is_read_once_from_left_to_right() {
    assert_eq!(decoded("~01"), "~1");
    assert_eq!(decoded("~10"), "/0");
}

#[test]
fn malformed_pointers_are_refused_at_their_offset() {
    use PointerError::{InvalidEscape, MissingSlash};
    let cases: [(&str, PointerError); 6] = [
        ("a/b", MissingSlash { offset: 0 }),
        ("~1", MissingSlash { offset: 0 }),
        (
            "/~2",
            InvalidEscape {
                offset: 1,
                byte: b'2',
            },
        ),
        ("/a~", InvalidEscape { offset: 2, byte: 0 }),
        ("/a~1/~", InvalidEscape { offset: 5, byte: 0 }),
        (
            "/a/~/b",
            InvalidEscape {
                offset: 3,
                byte: b'/',
            },
        ),
    ];
    for (pointer, refusal) in cases {
        assert_eq!(validate(pointer), Err(refusal), "{pointer:?}");
        assert!(Tokens::new(pointer).is_err(), "{pointer:?}");
    }
}

#[test]
fn a_refused_token_writes_nothing() {
    let mut out = [0xaa; 8];
    assert_eq!(
        decode_token_to_slice("a~2", &mut out),
        Err(PointerError::InvalidEscape {
            offset: 1,
            byte: b'2'
        })
    );
    assert_eq!(out, [0xaa; 8]);
    assert_eq!(
        decode_token_to_slice("a~1b", &mut out[..2]),
        Err(PointerError::OutputTooShort {
            needed: 3,
            available: 2
        })
    );
    assert_eq!(out, [0xaa; 8]);
}

#[test]
fn token_pieces_write_the_same_escapes_as_the_slice_writer() {
    for name in [
        "",
        "plain",
        "a/b",
        "~",
        "/~",
        "a~1b/c~0",
        "e\u{e9}/\u{1f600}~",
    ] {
        let mut expected = vec![0; name.len() * 2];
        let written = encode_token_to_slice(name, &mut expected).expect("fits");
        let mut pieces = String::new();
        encode_token_pieces::<core::convert::Infallible>(name, |piece| {
            assert!(!piece.is_empty(), "{name:?} writes no empty piece");
            pieces.push_str(piece);
            Ok(())
        })
        .expect("an infallible sink");
        assert_eq!(pieces.as_bytes(), &expected[..written], "{name:?}");
    }
}

#[test]
fn a_refusing_sink_stops_the_writer_and_keeps_its_error() {
    #[derive(Debug, PartialEq)]
    struct Full(usize);
    let mut calls = 0;
    let result = encode_token_pieces("a/b/c", |_piece| {
        calls += 1;
        if calls == 2 { Err(Full(calls)) } else { Ok(()) }
    });
    assert_eq!(result, Err(Full(2)));
    assert_eq!(calls, 2, "no piece follows the refusal");
}
