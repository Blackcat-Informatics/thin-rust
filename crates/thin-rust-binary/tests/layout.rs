// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Observable placement, dependency and budget boundaries.

#![forbid(unsafe_code)]

use thin_rust_binary::{
    Direction, Error, Event, Field, Guard, Id, Kind, Operand, Order, Position, Value, execute,
};

const FIRST: Id = Id { field: 0, index: 0 };
const OCTET: Kind<'static> = Kind::Unsigned {
    bits: 8,
    order: Order::Big,
};

/// The same bit offsets have different physical order, including across empty chunks.
#[test]
fn packed_fields_cross_chunk_boundaries_in_declared_order() -> Result<(), Error> {
    let fields = [
        Field::once(
            4,
            Kind::Unsigned {
                bits: 8,
                order: Order::Little,
            },
        ),
        Field::once(4, OCTET),
        Field::once(8, Kind::Exact(&[0x39])),
    ];
    let mut out = [Event::default(); 3];
    let events = execute(
        &[&[], &[0xce], &[], &[0x39], &[]],
        &fields,
        &mut out,
        32,
        || false,
    )?;
    assert_eq!(events[0].value, Value::Unsigned(0x9c));
    assert_eq!(events[1].value, Value::Unsigned(0xe3));
    assert_eq!(events[2].value, Value::Exact);
    Ok(())
}

/// A later event cannot stand in for a skipped operand with the same output slot.
#[test]
fn conditional_fields_preserve_dependency_identity() {
    let condition = Guard {
        source: FIRST,
        mask: 1,
        expected: 1,
    };
    let missing = Id { field: 1, index: 0 };
    let mut fields = [
        Field::once(0, OCTET),
        Field {
            guard: Some(condition),
            ..Field::once(8, Kind::Region(8))
        },
        Field::once(8, OCTET),
        Field {
            count: Operand::Earlier(missing),
            ..Field::once(8, OCTET)
        },
    ];
    let mut out = [Event::default(); 4];
    assert_eq!(
        execute(&[&[0, 1]], &fields, &mut out, 30, || false),
        Err(Error::Missing(missing))
    );
    assert_eq!(
        execute(&[&[1, 1]], &fields, &mut out, 30, || false),
        Err(Error::NotInteger(missing))
    );
    fields[3].guard = Some(condition);
    let events = execute(&[&[0, 1]], &fields, &mut out, 30, || false);
    assert_eq!(events.map(<[Event]>::len), Ok(2));
}

/// A run has to fit both its coordinate space and its caller's output.
#[test]
fn runs_check_extent_and_storage_before_access() {
    let mut field = Field {
        count: Operand::Literal(2),
        ..Field::once(0, Kind::Exact(b"x"))
    };
    let mut out = [Event::default(); 1];
    assert_eq!(
        execute(&[b"yz"], &[field], &mut out, 10, || false),
        Err(Error::Capacity(0))
    );
    field.count = Operand::Literal(u64::MAX);
    assert_eq!(
        execute(&[], &[field], &mut out, 10, || false),
        Err(Error::Overflow)
    );
    field = Field::once(u64::MAX, Kind::Region(1));
    assert_eq!(
        execute(&[], &[field], &mut out, 10, || false),
        Err(Error::Overflow)
    );
    field = Field::once(
        0,
        Kind::Unsigned {
            bits: 65,
            order: Order::Big,
        },
    );
    assert_eq!(
        execute(&[], &[field], &mut out, 10, || false),
        Err(Error::Width(0))
    );
}

/// Check forward alignment before the target, and retain the precise offending byte.
#[test]
fn a_displacement_must_land_on_the_declared_boundary() {
    let fields = [
        Field::once(0, OCTET),
        Field {
            at: Position::Relative {
                origin_bytes: 1,
                distance: FIRST,
                direction: Direction::Forward,
                alignment: 2,
            },
            ..Field::once(0, Kind::Exact(b"ab"))
        },
    ];
    let mut out = [Event::default(); 2];
    assert_eq!(
        execute(&[b"\x02_ab"], &fields, &mut out, 20, || false),
        Err(Error::Alignment(1))
    );
    assert_eq!(
        execute(&[b"\x01_a", b"c"], &fields, &mut out, 20, || false),
        Err(Error::Mismatch(3))
    );
}

/// The cursor charges empty chunks and can stop while crossing them.
#[test]
fn work_and_stop_are_enforced_inside_a_field() {
    let mut out = [Event::default(); 1];
    let fields = [Field::once(0, Kind::Exact(b"xy"))];
    let chunks = [b"x".as_slice(), &[], b"y"];
    // Three chunks, a field and occurrence, two octets, two crossings.
    assert_eq!(
        execute(&chunks, &fields, &mut out, 8, || false),
        Err(Error::Work)
    );
    assert_eq!(
        execute(&chunks, &fields, &mut out, 9, || false).map(<[Event]>::len),
        Ok(1)
    );
    let mut permits = 8;
    let result = execute(&chunks, &fields, &mut out, 9, || {
        permits -= 1;
        permits == 0
    });
    assert_eq!(result, Err(Error::Cancelled));
}
