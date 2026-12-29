// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The deterministic output of the writer and what it refuses.

use crate::{LAX, WIDE, hex, rewrite, write};
use thin_rust_cbor::{
    Error,
    Event::{self, BeginArray, BeginMap, Bignum, End, Null, Simple, Tag, Text, Unsigned},
    Kind, Writer,
};

/// Section 4.2.1 gives the last argument of each length of a head.
#[test]
fn a_head_takes_the_fewest_bytes() {
    for (value, expected) in [
        (23, "17"),
        (24, "1818"),
        (255, "18ff"),
        (256, "190100"),
        (65_535, "19ffff"),
        (65_536, "1a00010000"),
        (4_294_967_295, "1affffffff"),
        (4_294_967_296, "1b0000000100000000"),
    ] {
        assert_eq!(write(&[Unsigned(value)], WIDE), Ok(hex(expected)));
    }
}

/// Longer forms of a value become the shortest one.
#[test]
fn a_lax_document_of_definite_lengths_becomes_deterministic() {
    for (lax, expected) in [
        ("1b0000000000000001", "01"),
        ("fa7f800000", "f97c00"),
        ("fb7ff8000000000000", "f97e00"),
        ("7f657374726561646d696e67ff", "6973747265616d696e67"),
        ("c240", "00"),
        ("c2420001", "01"),
        ("c34100", "20"),
        ("c348ffffffffffffffff", "3bffffffffffffffff"),
        ("c24a00010000000000000000", "c249010000000000000000"),
    ] {
        assert_eq!(rewrite(&hex(lax), LAX), Ok(hex(expected)), "{lax}");
    }
}

#[test]
fn a_document_without_a_deterministic_form_is_refused() {
    let map = BeginMap(Some(2));
    let list = BeginArray(Some(1));
    let cases: [(&[Event<'_>], Kind, usize); 14] = [
        (&[BeginArray(None)], Kind::Indefinite, 0),
        (&[BeginMap(None)], Kind::Indefinite, 0),
        (&[list, End], Kind::Indefinite, 1),
        (&[list, Tag(2)], Kind::Bignum, 1),
        (&[list, Tag(3)], Kind::Bignum, 1),
        (&[list, Simple(24)], Kind::Reserved, 1),
        (&[list, Simple(31)], Kind::Reserved, 1),
        (&[map, Text("aa"), Null, Text("z")], Kind::KeyOrder, 5),
        (&[map, Text("a"), Null, Text("a")], Kind::DuplicateKey, 4),
        (&[map, list, Null, Null, list, Null], Kind::DuplicateKey, 4),
        (&[Null, Null], Kind::Trailing, 1),
        (&[], Kind::Truncated, 0),
        (&[map, Null], Kind::Truncated, 2),
        (&[Tag(1)], Kind::Truncated, 1),
    ];
    for (document, kind, offset) in cases {
        assert_eq!(
            write(document, WIDE),
            Err(Error { kind, offset }),
            "{document:?}"
        );
    }
}

/// The output never holds part of a refused document.
#[test]
fn a_refusal_restores_the_output_and_is_final() {
    let mut out = b"before".to_vec();
    let mut writer = Writer::new(&mut out, WIDE);
    assert_eq!(writer.event(BeginArray(Some(2))), Ok(()));
    assert_eq!(
        writer.event(End),
        Err(Error {
            kind: Kind::Indefinite,
            offset: 1
        })
    );
    assert_eq!(
        writer.event(Null),
        Err(Error {
            kind: Kind::Indefinite,
            offset: 1
        })
    );
    assert_eq!(
        writer.finish(),
        Err(Error {
            kind: Kind::Indefinite,
            offset: 1
        })
    );
    assert_eq!(out, b"before");

    let mut writer = Writer::new(&mut out, WIDE);
    assert_eq!(writer.event(BeginArray(Some(2))), Ok(()));
    assert_eq!(
        writer.finish(),
        Err(Error {
            kind: Kind::Truncated,
            offset: 1
        })
    );
    assert_eq!(out, b"before");

    let digits = Bignum {
        negative: false,
        digits: &[0, 7],
    };
    let mut writer = Writer::new(&mut out, WIDE);
    assert_eq!(writer.event(digits), Ok(()));
    assert_eq!(writer.finish(), Ok(()));
    assert_eq!(out, b"before\x07");
}
