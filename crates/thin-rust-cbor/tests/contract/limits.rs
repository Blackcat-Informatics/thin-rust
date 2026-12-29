// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Each limit accepts its value and refuses the next one.

use crate::{LAX, STRICT, WIDE, hex, read, write};
use thin_rust_cbor::{
    Error,
    Event::{BeginArray, Bignum, Bytes, Null, Text},
    Kind, Limits,
};

#[test]
fn a_reader_refuses_the_first_value_over_each_limit() {
    let input = Limits { input: 2, ..WIDE };
    let depth = Limits { depth: 2, ..WIDE };
    let string = Limits { string: 3, ..WIDE };
    let events = Limits { events: 3, ..WIDE };
    for (limits, accepted, refused, kind, offset) in [
        (input, "1818", "1903e8", Kind::Input, 2),
        (depth, "8180", "818180", Kind::Depth, 2),
        (depth, "9f9fffff", "9f9f9fffffff", Kind::Depth, 2),
        (depth, "81a10000", "81a18000", Kind::Depth, 2),
        (string, "8143010203", "814401020304", Kind::String, 1),
        (string, "8163616263", "816461626364", Kind::String, 1),
        (
            string,
            "815f4201024103ff",
            "815f420102420304ff",
            Kind::String,
            1,
        ),
        (
            string,
            "817f6261626163ff",
            "817f626162626364ff",
            Kind::String,
            1,
        ),
        (string, "81c243010203", "81c24401020304", Kind::String, 1),
        (events, "820102", "83010203", Kind::Events, 3),
        (events, "9f01ff", "9f0102ff", Kind::Events, 3),
        (events, "81c100", "82c10000", Kind::Events, 3),
    ] {
        assert_eq!(
            read(&hex(accepted), LAX, limits, |_| {}),
            Ok(()),
            "{accepted}"
        );
        let result = read(&hex(refused), LAX, limits, |_| {});
        assert_eq!(result, Err(Error { kind, offset }), "{refused}");
    }
}

#[test]
fn a_writer_refuses_the_first_value_over_each_limit() {
    let one = BeginArray(Some(1));
    let two = BeginArray(Some(2));
    let empty = BeginArray(Some(0));
    let bignum = Bignum {
        negative: false,
        digits: &[1; 9],
    };
    let output = |output| Limits { output, ..WIDE };
    let string = |string| Limits { string, ..WIDE };
    let depth = |depth| Limits { depth, ..WIDE };
    let events = |events| Limits { events, ..WIDE };
    for (document, exact, less, kind, offset) in [
        (
            &[one, Bytes(b"abc")][..],
            output(5),
            output(4),
            Kind::Output,
            1,
        ),
        (&[one, bignum], output(12), output(11), Kind::Output, 1),
        (&[one, Null], output(2), output(1), Kind::Output, 1),
        (&[one, Text("abc")], string(3), string(2), Kind::String, 1),
        (&[one, bignum], string(9), string(8), Kind::String, 1),
        (&[one, empty], depth(2), depth(1), Kind::Depth, 1),
        (&[two, Null, Null], events(3), events(2), Kind::Events, 2),
    ] {
        assert!(write(document, exact).is_ok(), "{document:?}");
        assert_eq!(
            write(document, less),
            Err(Error { kind, offset }),
            "{document:?}"
        );
    }
}

/// Depth uses the heap: this nesting would overflow the stack of a test thread
/// if a call held each level.
#[test]
fn deep_nesting_needs_no_call_stack() {
    const DEPTH: usize = 50_000;
    let limits = Limits {
        depth: DEPTH,
        ..WIDE
    };
    let mut input = vec![0x81; DEPTH - 1];
    input.push(0x80);
    assert_eq!(read(&input, STRICT, limits, |_| {}), Ok(()));
    let mut events = vec![BeginArray(Some(1)); DEPTH - 1];
    events.push(BeginArray(Some(0)));
    assert_eq!(write(&events, limits).as_deref(), Ok(&input[..]));

    input.insert(0, 0x81);
    assert_eq!(
        read(&input, STRICT, limits, |_| {}),
        Err(Error {
            kind: Kind::Depth,
            offset: DEPTH
        })
    );
}
