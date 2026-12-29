// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Every example of RFC 8949, Appendix A.

use crate::{LAX, STRICT, WIDE, check, hex, read, rewrite, write};
use thin_rust_cbor::{
    Error,
    Event::{
        self, BeginArray, BeginMap, Bignum, Bool, Bytes, End, Float, Negative, Null, Simple, Tag,
        Text, Undefined, Unsigned,
    },
    Float::{Double, Half, Single},
    Kind,
};

const TWO_64: &[u8] = &[1, 0, 0, 0, 0, 0, 0, 0, 0];

/// The examples in deterministic encoding.
const DETERMINISTIC: &[(&str, &[Event<'_>])] = &[
    ("00", &[Unsigned(0)]),
    ("01", &[Unsigned(1)]),
    ("0a", &[Unsigned(10)]),
    ("17", &[Unsigned(23)]),
    ("1818", &[Unsigned(24)]),
    ("1819", &[Unsigned(25)]),
    ("1864", &[Unsigned(100)]),
    ("1903e8", &[Unsigned(1000)]),
    ("1a000f4240", &[Unsigned(1_000_000)]),
    ("1b000000e8d4a51000", &[Unsigned(1_000_000_000_000)]),
    ("1bffffffffffffffff", &[Unsigned(u64::MAX)]),
    (
        "c249010000000000000000",
        &[Bignum {
            negative: false,
            digits: TWO_64,
        }],
    ),
    ("3bffffffffffffffff", &[Negative(u64::MAX)]),
    (
        "c349010000000000000000",
        &[Bignum {
            negative: true,
            digits: TWO_64,
        }],
    ),
    ("20", &[Negative(0)]),
    ("29", &[Negative(9)]),
    ("3863", &[Negative(99)]),
    ("3903e7", &[Negative(999)]),
    ("f90000", &[Float(Half(0))]),
    ("f98000", &[Float(Half(0x8000))]),
    ("f93c00", &[Float(Half(0x3c00))]),
    (
        "fb3ff199999999999a",
        &[Float(Double(0x3ff1_9999_9999_999a))],
    ),
    ("f93e00", &[Float(Half(0x3e00))]),
    ("f97bff", &[Float(Half(0x7bff))]),
    ("fa47c35000", &[Float(Single(0x47c3_5000))]),
    ("fa7f7fffff", &[Float(Single(0x7f7f_ffff))]),
    (
        "fb7e37e43c8800759c",
        &[Float(Double(0x7e37_e43c_8800_759c))],
    ),
    ("f90001", &[Float(Half(1))]),
    ("f90400", &[Float(Half(0x0400))]),
    ("f9c400", &[Float(Half(0xc400))]),
    (
        "fbc010666666666666",
        &[Float(Double(0xc010_6666_6666_6666))],
    ),
    ("f97c00", &[Float(Half(0x7c00))]),
    ("f97e00", &[Float(Half(0x7e00))]),
    ("f9fc00", &[Float(Half(0xfc00))]),
    ("f4", &[Bool(false)]),
    ("f5", &[Bool(true)]),
    ("f6", &[Null]),
    ("f7", &[Undefined]),
    ("f0", &[Simple(16)]),
    ("f8ff", &[Simple(255)]),
    (
        "c074323031332d30332d32315432303a30343a30305a",
        &[Tag(0), Text("2013-03-21T20:04:00Z")],
    ),
    ("c11a514b67b0", &[Tag(1), Unsigned(1_363_896_240)]),
    (
        "c1fb41d452d9ec200000",
        &[Tag(1), Float(Double(0x41d4_52d9_ec20_0000))],
    ),
    ("d74401020304", &[Tag(23), Bytes(&[1, 2, 3, 4])]),
    ("d818456449455446", &[Tag(24), Bytes(b"dIETF")]),
    (
        "d82076687474703a2f2f7777772e6578616d706c652e636f6d",
        &[Tag(32), Text("http://www.example.com")],
    ),
    ("40", &[Bytes(&[])]),
    ("4401020304", &[Bytes(&[1, 2, 3, 4])]),
    ("60", &[Text("")]),
    ("6161", &[Text("a")]),
    ("6449455446", &[Text("IETF")]),
    ("62225c", &[Text("\"\\")]),
    ("62c3bc", &[Text("\u{fc}")]),
    ("63e6b0b4", &[Text("\u{6c34}")]),
    ("64f0908591", &[Text("\u{10151}")]),
    ("80", &[BeginArray(Some(0))]),
    (
        "83010203",
        &[BeginArray(Some(3)), Unsigned(1), Unsigned(2), Unsigned(3)],
    ),
    (
        "8301820203820405",
        &[
            BeginArray(Some(3)),
            Unsigned(1),
            BeginArray(Some(2)),
            Unsigned(2),
            Unsigned(3),
            BeginArray(Some(2)),
            Unsigned(4),
            Unsigned(5),
        ],
    ),
    ("a0", &[BeginMap(Some(0))]),
    (
        "a201020304",
        &[
            BeginMap(Some(2)),
            Unsigned(1),
            Unsigned(2),
            Unsigned(3),
            Unsigned(4),
        ],
    ),
    (
        "a26161016162820203",
        &[
            BeginMap(Some(2)),
            Text("a"),
            Unsigned(1),
            Text("b"),
            BeginArray(Some(2)),
            Unsigned(2),
            Unsigned(3),
        ],
    ),
    (
        "826161a161626163",
        &[
            BeginArray(Some(2)),
            Text("a"),
            BeginMap(Some(1)),
            Text("b"),
            Text("c"),
        ],
    ),
    (
        "a56161614161626142616361436164614461656145",
        &[
            BeginMap(Some(5)),
            Text("a"),
            Text("A"),
            Text("b"),
            Text("B"),
            Text("c"),
            Text("C"),
            Text("d"),
            Text("D"),
            Text("e"),
            Text("E"),
        ],
    ),
];

/// The examples that the deterministic mode refuses, with cause and offset.
const LAX_ONLY: &[(&str, &[Event<'_>], Kind, usize)] = &[
    ("fa7f800000", &[Float(Single(0x7f80_0000))], Kind::Float, 0),
    ("fa7fc00000", &[Float(Single(0x7fc0_0000))], Kind::Float, 0),
    ("faff800000", &[Float(Single(0xff80_0000))], Kind::Float, 0),
    (
        "fb7ff0000000000000",
        &[Float(Double(0x7ff0 << 48))],
        Kind::Float,
        0,
    ),
    (
        "fb7ff8000000000000",
        &[Float(Double(0x7ff8 << 48))],
        Kind::Float,
        0,
    ),
    (
        "fbfff0000000000000",
        &[Float(Double(0xfff0 << 48))],
        Kind::Float,
        0,
    ),
    (
        "5f42010243030405ff",
        &[Bytes(&[1, 2, 3, 4, 5])],
        Kind::Indefinite,
        0,
    ),
    (
        "7f657374726561646d696e67ff",
        &[Text("streaming")],
        Kind::Indefinite,
        0,
    ),
    ("9fff", &[BeginArray(None), End], Kind::Indefinite, 0),
    (
        "9f018202039f0405ffff",
        &[
            BeginArray(None),
            Unsigned(1),
            BeginArray(Some(2)),
            Unsigned(2),
            Unsigned(3),
            BeginArray(None),
            Unsigned(4),
            Unsigned(5),
            End,
            End,
        ],
        Kind::Indefinite,
        0,
    ),
    (
        "9f01820203820405ff",
        &[
            BeginArray(None),
            Unsigned(1),
            BeginArray(Some(2)),
            Unsigned(2),
            Unsigned(3),
            BeginArray(Some(2)),
            Unsigned(4),
            Unsigned(5),
            End,
        ],
        Kind::Indefinite,
        0,
    ),
    (
        "83018202039f0405ff",
        &[
            BeginArray(Some(3)),
            Unsigned(1),
            BeginArray(Some(2)),
            Unsigned(2),
            Unsigned(3),
            BeginArray(None),
            Unsigned(4),
            Unsigned(5),
            End,
        ],
        Kind::Indefinite,
        5,
    ),
    (
        "83019f0203ff820405",
        &[
            BeginArray(Some(3)),
            Unsigned(1),
            BeginArray(None),
            Unsigned(2),
            Unsigned(3),
            End,
            BeginArray(Some(2)),
            Unsigned(4),
            Unsigned(5),
        ],
        Kind::Indefinite,
        2,
    ),
    (
        "bf61610161629f0203ffff",
        &[
            BeginMap(None),
            Text("a"),
            Unsigned(1),
            Text("b"),
            BeginArray(None),
            Unsigned(2),
            Unsigned(3),
            End,
            End,
        ],
        Kind::Indefinite,
        0,
    ),
    (
        "826161bf61626163ff",
        &[
            BeginArray(Some(2)),
            Text("a"),
            BeginMap(None),
            Text("b"),
            Text("c"),
            End,
        ],
        Kind::Indefinite,
        3,
    ),
    (
        "bf6346756ef563416d7421ff",
        &[
            BeginMap(None),
            Text("Fun"),
            Bool(true),
            Text("Amt"),
            Negative(1),
            End,
        ],
        Kind::Indefinite,
        0,
    ),
];

/// The arrays of 1 to 25, whose events a range gives.
const COUNTED: &str = "98190102030405060708090a0b0c0d0e0f101112131415161718181819";
const COUNTED_INDEFINITE: &str = "9f0102030405060708090a0b0c0d0e0f101112131415161718181819ff";

fn assert_events(input: &[u8], policy: thin_rust_cbor::Policy<'_>, expected: &[Event<'_>]) {
    let mut rest = expected.iter();
    let result = read(input, policy, WIDE, |event| {
        assert_eq!(Some(&event), rest.next(), "{input:02x?}");
    });
    assert_eq!(result, Ok(()), "{input:02x?}");
    assert_eq!(rest.next(), None, "{input:02x?}");
}

#[test]
fn deterministic_examples_read_in_both_modes_and_write_the_same_bytes() {
    for (text, expected) in DETERMINISTIC {
        let input = hex(text);
        assert_events(&input, LAX, expected);
        assert_events(&input, STRICT, expected);
        assert_eq!(write(expected, WIDE).as_deref(), Ok(&input[..]), "{text}");
    }
    let mut expected = vec![BeginArray(Some(25))];
    expected.extend((1..=25).map(Unsigned));
    assert_events(&hex(COUNTED), STRICT, &expected);
    assert_eq!(write(&expected, WIDE), Ok(hex(COUNTED)));
}

#[test]
fn other_examples_read_in_the_lax_mode_alone() {
    for (text, expected, kind, offset) in LAX_ONLY {
        let input = hex(text);
        assert_events(&input, LAX, expected);
        assert_eq!(
            check(&input, STRICT),
            Err(Error {
                kind: *kind,
                offset: *offset
            }),
            "{text}"
        );
    }
    let input = hex(COUNTED_INDEFINITE);
    let mut expected = vec![BeginArray(None)];
    expected.extend((1..=25).map(Unsigned));
    expected.push(End);
    assert_events(&input, LAX, &expected);
    assert_eq!(
        check(&input, STRICT),
        Err(Error {
            kind: Kind::Indefinite,
            offset: 0
        })
    );
}

fn examples() -> impl Iterator<Item = Vec<u8>> {
    let strict = DETERMINISTIC.iter().map(|(text, _)| *text);
    let lax = LAX_ONLY.iter().map(|(text, ..)| *text);
    strict
        .chain(lax)
        .chain([COUNTED, COUNTED_INDEFINITE])
        .map(hex)
}

/// No part of an item passes for an item, and the refusal names its end.
#[test]
fn every_proper_prefix_is_refused_where_it_ends() {
    for input in examples() {
        for end in 0..input.len() {
            assert_eq!(
                check(&input[..end], LAX),
                Err(Error {
                    kind: Kind::Truncated,
                    offset: end
                }),
                "{:02x?}",
                &input[..end]
            );
            assert!(check(&input[..end], STRICT).is_err());
        }
    }
}

/// What the deterministic mode accepts is exactly what the writer produces,
/// and damaged input gives a refusal instead of a panic.
#[test]
fn damaged_examples_are_refused_or_rewritten_to_the_same_bytes() {
    let mut accepted = 0;
    for mut input in examples() {
        for at in 0..input.len() {
            let original = input[at];
            for value in 0..=u8::MAX {
                input[at] = value;
                let _ = check(&input, LAX);
                if let Ok(output) = rewrite(&input, STRICT) {
                    accepted += 1;
                    assert_eq!(output, input);
                }
            }
            input[at] = original;
        }
    }
    assert!(accepted > 1000, "the damage left only {accepted} documents");
}
