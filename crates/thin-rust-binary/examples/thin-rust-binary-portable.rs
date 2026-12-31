// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! A two-entry table followed by a marker and a backward byte displacement.

#![forbid(unsafe_code)]

use thin_rust_binary::{
    Direction, Error, Event, Field, Guard, Id, Kind, Operand, Order, Position, Value,
};

const COUNT: Id = Id { field: 0, index: 0 };
const DISTANCE: Id = Id { field: 3, index: 0 };
const FIELDS: &[Field<'static>] = &[
    Field::once(
        0,
        Kind::Unsigned {
            bits: 8,
            order: Order::Little,
        },
    ),
    Field {
        count: Operand::Earlier(COUNT),
        ..Field::once(
            16,
            Kind::Unsigned {
                bits: 16,
                order: Order::Little,
            },
        )
    },
    Field::once(48, Kind::Exact(&[0x82, 3, 0x1b])),
    Field::once(
        72,
        Kind::Unsigned {
            bits: 64,
            order: Order::Big,
        },
    ),
    Field {
        at: Position::Relative {
            origin_bytes: 6,
            distance: DISTANCE,
            direction: Direction::Backward,
            alignment: 2,
        },
        kind: Kind::Exact(&[2, 1]),
        count: Operand::Literal(1),
        guard: Some(Guard {
            source: COUNT,
            mask: 2,
            expected: 2,
        }),
    },
];

fn check(chunks: &[&[u8]]) -> Result<(), Error> {
    let mut output = [Event::default(); 6];
    let events = thin_rust_binary::execute(chunks, FIELDS, &mut output, 100, || false)?;
    let expected = [
        (0, 0, 0, 8, Value::Unsigned(2)),
        (1, 0, 16, 16, Value::Unsigned(258)),
        (1, 1, 32, 16, Value::Unsigned(2)),
        (2, 0, 48, 24, Value::Exact),
        (3, 0, 72, 64, Value::Unsigned(4)),
        (4, 0, 16, 16, Value::Exact),
    ];
    assert_eq!(events.len(), expected.len());
    for (event, (field, index, start_bit, width_bits, value)) in events.iter().zip(expected) {
        assert_eq!(event.id, Id { field, index });
        assert_eq!(event.start_bit, start_bit);
        assert_eq!(event.width_bits, width_bits);
        assert_eq!(event.value, value);
    }
    Ok(())
}

fn main() {
    let mut bytes = [2, 0, 2, 1, 2, 0, 0x82, 3, 0x1b, 0, 0, 0, 0, 0, 0, 0, 4];
    assert_eq!(check(&[&bytes]), Ok(()));
    assert_eq!(
        check(&[&bytes[..3], &[], &bytes[3..8], &bytes[8..12], &bytes[12..]]),
        Ok(())
    );
    let mut out = [Event::default(); 6];
    assert_eq!(
        thin_rust_binary::execute(&[&bytes[..16]], FIELDS, &mut out, 100, || false),
        Err(Error::Truncated {
            end_bit: 136,
            available_bits: 128
        })
    );
    bytes[16] = 7;
    assert_eq!(
        thin_rust_binary::execute(&[&bytes], FIELDS, &mut out, 100, || false),
        Err(Error::Overflow)
    );
    assert_eq!(
        thin_rust_binary::execute(&[&bytes], &FIELDS[1..], &mut out, 100, || false),
        Err(Error::Missing(COUNT))
    );
    assert_eq!(
        thin_rust_binary::execute(&[&bytes], FIELDS, &mut out, 100, || true),
        Err(Error::Cancelled)
    );
}
