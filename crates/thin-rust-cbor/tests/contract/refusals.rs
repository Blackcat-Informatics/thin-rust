// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! What a reader refuses, and the identity of each refusal.

use crate::{LAX, STRICT, WIDE, check, hex, read};
use thin_rust_cbor::{Error, Event, Kind, Policy, Reader};
use thin_rust_testkit::error_capture::Capture;

/// The examples of RFC 8949, Appendix F, by the subkinds of that appendix.
#[test]
fn input_that_is_not_well_formed_is_refused_by_its_cause() {
    for (kind, cases) in [
        (
            Kind::Truncated,
            "18, 19, 1a, 1b, 1901, 1a0102, 1b01020304050607, 38, 58, 78, 98, 9a01ff00, b8, d8, \
             f8, f900, fa0000, fb000000, 41, 61, 5affffffff00, 5bffffffffffffffff010203, \
             7affffffff00, 7b7fffffffffffffff010203, 81, 818181818181818181, 8200, a1, a20102, \
             a100, a2000000, c0, 5f4100, 7f6100, 9f, 9f0102, bf, bf01020102, 819f, 9f8000, \
             9f9f9f9f9fffffffff, 9f819f819f9fffffff",
        ),
        (
            Kind::Reserved,
            "1c, 1d, 1e, 3c, 3d, 3e, 5c, 5d, 5e, 7c, 7d, 7e, 9c, 9d, 9e, bc, bd, be, dc, dd, de, \
             fc, fd, fe, f800, f801, f818, f81f, 1f, 3f, df",
        ),
        (
            Kind::Chunk,
            "5f00ff, 5f21ff, 5f6100ff, 5f80ff, 5fa0ff, 5fc000ff, 5fe0ff, 7f4100ff, 5f5f4100ffff, \
             7f7f6100ffff",
        ),
        (
            Kind::Break,
            "ff, 81ff, 8200ff, a1ff, a1ff00, a100ff, a20000ff, 9f81ff, 9f829f819f9fffffffff, \
             bf00ff, bf000000ff, c0ff",
        ),
    ] {
        for case in cases.split(',').map(str::trim) {
            let result = check(&hex(case), LAX);
            assert_eq!(result.map_err(|error| error.kind), Err(kind), "{case}");
        }
    }
}

#[test]
fn a_refusal_in_both_modes_names_the_offset_of_the_fault() {
    for (case, kind, offset) in [
        ("0000", Kind::Trailing, 1),
        ("62c0ae", Kind::Utf8, 1),
        ("826161 6361ff62", Kind::Utf8, 5),
        ("81c600", Kind::Tag, 1),
        ("8200ff", Kind::Break, 2),
        ("8200fe", Kind::Reserved, 2),
    ] {
        for policy in [LAX, STRICT] {
            assert_eq!(
                check(&hex(case), policy),
                Err(Error { kind, offset }),
                "{case}"
            );
        }
    }
    // A code point does not continue in the next chunk (section 3.2.3).
    assert_eq!(
        check(&hex("7f61c361bcff"), LAX),
        Err(Error {
            kind: Kind::Utf8,
            offset: 2
        })
    );
    assert_eq!(
        check(&hex("5f410000ff"), LAX),
        Err(Error {
            kind: Kind::Chunk,
            offset: 3
        })
    );
}

/// Section 4.2.1. The lax mode accepts each case.
#[test]
fn the_deterministic_mode_refuses_each_longer_or_unordered_form() {
    for (case, kind, offset) in [
        ("8118 17", Kind::Head, 1),
        ("8119 00ff", Kind::Head, 1),
        ("811a 0000ffff", Kind::Head, 1),
        ("811b 00000000ffffffff", Kind::Head, 1),
        ("3817", Kind::Head, 0),
        ("580161", Kind::Head, 0),
        ("780161", Kind::Head, 0),
        ("980100", Kind::Head, 0),
        ("b8010000", Kind::Head, 0),
        ("d80100", Kind::Head, 0),
        ("c25809010000000000000000", Kind::Head, 1),
        ("81c24101", Kind::Integer, 1),
        ("c348ffffffffffffffff", Kind::Integer, 0),
        ("c24a00010000000000000000", Kind::Integer, 0),
        ("81fa3fc00000", Kind::Float, 1),
        ("fb40f86a0000000000", Kind::Float, 0),
        ("a202000100", Kind::KeyOrder, 3),
        ("a262616100617a00", Kind::KeyOrder, 5),
        ("a2811864008101 00", Kind::KeyOrder, 5),
        ("81a201000100", Kind::DuplicateKey, 4),
        ("a2a1010200a1010200", Kind::DuplicateKey, 5),
        ("a2c10100c10100", Kind::DuplicateKey, 4),
    ] {
        let input = hex(case);
        assert_eq!(check(&input, LAX), Ok(()), "{case}");
        assert_eq!(check(&input, STRICT), Err(Error { kind, offset }), "{case}");
    }
}

/// The keys of the example in section 4.2.1, in one map.
#[test]
fn map_keys_ascend_by_their_encoded_bytes() {
    let input = hex("a8 0a00 186400 2000 617a00 62616100 81186400 812000 f400");
    assert_eq!(check(&input, STRICT), Ok(()));
}

#[test]
fn a_lax_reader_keeps_repeated_keys_and_leading_zeros_in_order() {
    let mut events = Vec::new();
    let input = hex("a3 0201 0102 02c2420001");
    let result = read(&input, LAX, WIDE, |event| events.push(format!("{event:?}")));
    assert_eq!(result, Ok(()));
    let bignum = Event::Bignum {
        negative: false,
        digits: &[0, 1],
    };
    let expected = [
        Event::BeginMap(Some(3)),
        Event::Unsigned(2),
        Event::Unsigned(1),
        Event::Unsigned(1),
        Event::Unsigned(2),
        Event::Unsigned(2),
        bignum,
    ];
    assert_eq!(events, expected.map(|event| format!("{event:?}")));
}

#[test]
fn a_bignum_in_chunks_reads_as_one_event() {
    let result = read(&hex("c35f41014102ff"), LAX, WIDE, |event| {
        let expected = Event::Bignum {
            negative: true,
            digits: &[1, 2],
        };
        assert_eq!(event, expected);
    });
    assert_eq!(result, Ok(()));
}

#[test]
fn a_tag_needs_the_admission_of_the_policy() {
    let policy = |tags| Policy { tags, ..LAX };
    let input = hex("d9d9f700");
    assert_eq!(check(&input, policy(&[55799])), Ok(()));
    assert_eq!(
        check(&input, policy(&[1])),
        Err(Error {
            kind: Kind::Tag,
            offset: 0
        })
    );
}

/// A caller that goes on after a refusal cannot read past the fault.
#[test]
fn a_refusal_is_final() {
    let input = hex("83 01 1c 02");
    let mut reader = Reader::new(&input, LAX, WIDE).expect("within the limit");
    while matches!(reader.next_event(), Ok(Some(_))) {}
    for _ in 0..2 {
        assert_eq!(
            reader.next_event(),
            Err(Error {
                kind: Kind::Reserved,
                offset: 2
            })
        );
    }
}

/// Callers match on these codes, so that a change of one breaks them.
#[test]
fn every_refusal_keeps_its_code() {
    for (kind, code) in [
        (Kind::Truncated, "cbor-truncated"),
        (Kind::Trailing, "cbor-trailing"),
        (Kind::Reserved, "cbor-reserved"),
        (Kind::Break, "cbor-break"),
        (Kind::Chunk, "cbor-chunk"),
        (Kind::Utf8, "cbor-utf8"),
        (Kind::Tag, "cbor-tag"),
        (Kind::Bignum, "cbor-bignum"),
        (Kind::Head, "cbor-head"),
        (Kind::Indefinite, "cbor-indefinite"),
        (Kind::Float, "cbor-float"),
        (Kind::Integer, "cbor-integer"),
        (Kind::KeyOrder, "cbor-key-order"),
        (Kind::DuplicateKey, "cbor-duplicate-key"),
        (Kind::Input, "cbor-input"),
        (Kind::Output, "cbor-output"),
        (Kind::Depth, "cbor-depth"),
        (Kind::String, "cbor-string"),
        (Kind::Events, "cbor-events"),
        (Kind::Allocation, "cbor-allocation"),
    ] {
        let error = Error { kind, offset: 7 };
        let capture = Capture::read(&error);
        assert_eq!((capture.code, capture.events.len()), (code, 1));
    }
}

/// Tag 2 or 3 over an item other than a byte string is well-formed but not a
/// bignum. A lax reader reads it as the tag, when the policy admits its number,
/// and a deterministic reader refuses it.
#[test]
fn tag_two_or_three_over_another_item_is_a_tag_for_lax_only() {
    let admitted = Policy {
        tags: &[2, 3],
        ..LAX
    };
    for number in [2, 3] {
        let input = hex(&format!("c{number}00"));
        let mut events = Vec::new();
        let result = read(&input, admitted, WIDE, |event| {
            events.push(format!("{event:?}"));
        });
        assert_eq!(result, Ok(()));
        assert_eq!(
            events,
            [
                format!("{:?}", Event::Tag(number)),
                format!("{:?}", Event::Unsigned(0))
            ]
        );
        assert_eq!(
            check(&input, Policy { tags: &[], ..LAX }),
            Err(Error {
                kind: Kind::Tag,
                offset: 0
            })
        );
        assert_eq!(
            check(
                &input,
                Policy {
                    tags: &[2, 3],
                    ..STRICT
                }
            ),
            Err(Error {
                kind: Kind::Bignum,
                offset: 0
            })
        );
    }
    // The tag's offset is the fault even inside an array.
    assert_eq!(
        check(
            &hex("81c200"),
            Policy {
                tags: &[2, 3],
                ..STRICT
            }
        ),
        Err(Error {
            kind: Kind::Bignum,
            offset: 1
        })
    );
    // The policy lists 2 and 3, so the break after the tag is the fault, and the
    // end of the input after it is the truncation.
    assert_eq!(
        check(&hex("c2ff"), admitted),
        Err(Error {
            kind: Kind::Break,
            offset: 1
        })
    );
    assert_eq!(
        check(&hex("c2"), admitted),
        Err(Error {
            kind: Kind::Truncated,
            offset: 1
        })
    );
}
