// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Files that the crate writes give back their schema and values, and a refused write
//! leaves the vector of the caller as it was.

#![forbid(unsafe_code)]

mod common;
#[path = "common/text.rs"]
mod text;

use common::WIDE;
use text::{column, schema};
use thin_rust_parquet::{
    Event, FieldSpec, LimitKind, Limits, Logical, MAX_DEPTH, ParquetError, ParquetFile,
    ParquetWriter, Physical, TimeUnit, TypeSpec, WriteLimits,
};

const ROOM: WriteLimits = WriteLimits {
    output_bytes: 1 << 20,
    memory_bytes: 1 << 20,
    depth: 16,
    fields: 256,
    rows: 1 << 16,
    cells: 1 << 16,
    text_bytes: 1 << 16,
    work: 1 << 20,
};

/// A row group as its rows and the parts of each column.
type Group<'e> = (usize, &'e [&'e [Event<'e>]]);

fn write_into(
    file: &mut Vec<u8>,
    fields: &[FieldSpec<'_>],
    metadata: &[(&str, Option<&str>)],
    groups: &[Group<'_>],
    limits: WriteLimits,
) -> Result<(), ParquetError> {
    let mut writer = ParquetWriter::new(fields, metadata, limits, file)?;
    for (rows, columns) in groups {
        writer.row_group(file, *rows, |group| {
            columns
                .iter()
                .try_for_each(|events| group.column(events.iter().copied()))
        })?;
    }
    writer.finish(file)
}

fn write(fields: &[FieldSpec<'_>], groups: &[Group<'_>]) -> Result<Vec<u8>, ParquetError> {
    let mut file = Vec::new();
    write_into(&mut file, fields, &[], groups, ROOM)?;
    Ok(file)
}

const NULL: Event<'_> = Event::Null { depth: 0 };
const NUMBER: FieldSpec<'_> = FieldSpec::new("n", Physical::Int32, None);
const TEXT: FieldSpec<'_> = FieldSpec::new("t", Physical::ByteArray, Some(Logical::String));

/// The field under the name that the format fixes for its place.
const fn named<'a>(name: &'a str, field: FieldSpec<'a>) -> FieldSpec<'a> {
    FieldSpec { name, ..field }
}

/// A type with a value, and the value as text.
type TypeCase = (Physical, Option<Logical>, Event<'static>, &'static str);

fn type_cases() -> Vec<TypeCase> {
    use Event::{Boolean, Bytes, Double, Float, Int32, Int64, Int96, Text};
    use Physical::{ByteArray, FixedLenByteArray};
    let time = |unit, utc| Some(Logical::Time { unit, utc });
    let at = |unit, utc| Some(Logical::Timestamp { unit, utc });
    let integer = |bits, signed| Some(Logical::Integer { bits, signed });
    let price = Some(Logical::Decimal {
        precision: 9,
        scale: 2,
    });
    let fixed = |width| FixedLenByteArray { width };
    let (milli, micro, nano) = (
        TimeUnit::Millisecond,
        TimeUnit::Microsecond,
        TimeUnit::Nanosecond,
    );
    vec![
        (Physical::Boolean, None, Boolean(true), "true"),
        (Physical::Int32, None, Int32(i32::MIN), "-2147483648"),
        (
            Physical::Int64,
            None,
            Int64(i64::MAX),
            "9223372036854775807",
        ),
        (
            Physical::Int96,
            None,
            Int96([7; 12]),
            "x070707070707070707070707",
        ),
        (Physical::Float, None, Float(-1.5), "-1.5"),
        (Physical::Double, None, Double(0.1), "0.1"),
        (ByteArray, None, Bytes(b"\xff\0"), "xff00"),
        (fixed(3), None, Bytes(b"abc"), "x616263"),
        (ByteArray, Some(Logical::String), Text("é"), "'é'"),
        (ByteArray, Some(Logical::Enum), Text("RED"), "'RED'"),
        (ByteArray, Some(Logical::Json), Text("{}"), "'{}'"),
        (ByteArray, Some(Logical::Bson), Bytes(b"b"), "x62"),
        (
            fixed(16),
            Some(Logical::Uuid),
            Bytes(&[1; 16]),
            "x01010101010101010101010101010101",
        ),
        (fixed(2), Some(Logical::Float16), Bytes(&[0, 60]), "x003c"),
        (
            fixed(12),
            Some(Logical::Interval),
            Bytes(&[2; 12]),
            "x020202020202020202020202",
        ),
        (Physical::Int32, price, Int32(1234), "1234"),
        (ByteArray, price, Bytes(&[4, 210]), "x04d2"),
        (Physical::Int32, Some(Logical::Date), Int32(-1), "-1"),
        (Physical::Int32, time(milli, true), Int32(5), "5"),
        (Physical::Int64, time(micro, false), Int64(6), "6"),
        (Physical::Int64, time(nano, true), Int64(7), "7"),
        (Physical::Int64, at(milli, false), Int64(8), "8"),
        (Physical::Int64, at(micro, true), Int64(9), "9"),
        (Physical::Int64, at(nano, false), Int64(10), "10"),
        (Physical::Int32, integer(8, true), Int32(-8), "-8"),
        (Physical::Int32, integer(16, false), Int32(16), "16"),
        (Physical::Int32, integer(32, false), Int32(-1), "-1"),
        (Physical::Int64, integer(64, true), Int64(64), "64"),
    ]
}

#[test]
fn every_physical_and_logical_type_gives_back_its_schema_and_values() -> Result<(), ParquetError> {
    for (physical, logical, value, expected) in type_cases() {
        let fields = [FieldSpec::new("v", physical, logical)];
        let file = write(&fields, &[(3, &[&[value, NULL, value]])])?;
        let mut file = ParquetFile::open(&file, WIDE)?;
        let kind = match logical {
            None => format!("v {physical:?}?"),
            Some(Logical::Decimal { .. }) => format!("v {physical:?}:decimal(9,2)?"),
            Some(logical) => format!("v {physical:?}:{logical:?}?"),
        };
        assert_eq!(schema(&file), [kind]);
        assert_eq!(
            column(&mut file, 0, 0)?,
            format!("{expected} _0 {expected}"),
            "{physical:?} {logical:?}"
        );
    }
    // A column of the null type has nulls and no value.
    let fields = [FieldSpec::new("v", Physical::Int32, Some(Logical::Unknown))];
    let file = write(&fields, &[(2, &[&[NULL, NULL]])])?;
    assert_eq!(column(&mut ParquetFile::open(&file, WIDE)?, 0, 0)?, "_0 _0");
    assert_eq!(
        write(&fields, &[(1, &[&[Event::Int32(0)]])]),
        Err(ParquetError::WrongValue {
            column: 0,
            event: 0
        })
    );
    Ok(())
}

const NESTED_COLUMNS: [&[Event<'_>]; 6] = {
    use Event::{Boolean, Close, Int32, Int64, Open, Text};
    const fn null(depth: usize) -> Event<'static> {
        Event::Null { depth }
    }
    [
        &[
            Open,
            Open,
            Text("a"),
            Text("b"),
            Close,
            null(1),
            Close, // [[a, b], null]
            Open,
            Open,
            Close,
            Close, // [[]]
            Open,
            Close, // []
            null(0),
        ],
        &[Int32(1), null(0), null(1), Int32(4)],
        &[
            Open,
            Boolean(true),
            Boolean(false),
            Close,
            null(0),
            Open,
            Close,
            Open,
            Boolean(true),
            Close,
        ],
        &[
            Open,
            Text("x"),
            Text("y"),
            Close,
            null(0),
            Open,
            Close,
            Open,
            Text("z"),
            Close,
        ],
        &[
            Open,
            Int64(1),
            null(1),
            Close,
            null(0),
            Open,
            Close,
            Open,
            Int64(9),
            Close,
        ],
        &[
            Open,
            Close,
            Open,
            Text("s"),
            Close,
            Open,
            Close,
            Open,
            Close,
        ],
    ]
};

#[test]
fn nested_columns_give_back_their_lists_and_nulls() -> Result<(), ParquetError> {
    let word = named("element", TEXT).required();
    let words = FieldSpec::nested("element", TypeSpec::List(&word));
    let key = named("key", TEXT).required();
    let flag = FieldSpec::new("element", Physical::Boolean, None).required();
    let flags = FieldSpec::nested("flags", TypeSpec::List(&flag)).required();
    let pair = [NUMBER, flags];
    let count = FieldSpec::new("value", Physical::Int64, None);
    let fields = [
        FieldSpec::nested("deep", TypeSpec::List(&words)),
        FieldSpec::nested("pair", TypeSpec::Struct(&pair)),
        FieldSpec::nested(
            "tags",
            TypeSpec::Map {
                key: &key,
                value: Some(&count),
            },
        ),
        FieldSpec::nested(
            "set",
            TypeSpec::Map {
                key: &key,
                value: None,
            },
        )
        .required(),
    ];
    let file = write(&fields, &[(4, &NESTED_COLUMNS)])?;
    let mut file = ParquetFile::open(&file, WIDE)?;
    assert_eq!(
        schema(&file),
        [
            "deep list<list<ByteArray:String>?>?",
            "pair struct<n:Int32?,flags:list<Boolean>>?",
            "tags map<ByteArray:String,Int64?>?",
            "set map<ByteArray:String,>",
        ]
    );
    let expected = [
        "[ [ 'a' 'b' ] _1 ] [ [ ] ] [ ] _0",
        "1 _0 _1 4",
        "[ true false ] _0 [ ] [ true ]",
        "[ 'x' 'y' ] _0 [ ] [ 'z' ]",
        "[ 1 _1 ] _0 [ ] [ 9 ]",
        "[ ] [ 's' ] [ ] [ ]",
    ];
    for (index, expected) in expected.iter().enumerate() {
        assert_eq!(column(&mut file, 0, index)?, *expected, "column {index}");
    }
    Ok(())
}

#[test]
fn runs_of_levels_of_every_length_are_read_back() -> Result<(), ParquetError> {
    // A run of eight takes a run of its own, and a shorter one is packed with its
    // neighbors, so these lengths pass each bound between the two forms.
    for first in 0..20 {
        for second in 0..20 {
            let events: Vec<_> = [
                (first, NULL),
                (second, Event::Int32(1)),
                (9, NULL),
                (3, Event::Int32(2)),
            ]
            .into_iter()
            .flat_map(|(count, event)| std::iter::repeat_n(event, count))
            .collect();
            let file = write(&[NUMBER], &[(events.len(), &[&events])])?;
            let mut file = ParquetFile::open(&file, WIDE)?;
            let read: Result<Vec<_>, _> = file.column(0, 0)?.collect();
            assert_eq!(read?, events, "{first} nulls and {second} values");
        }
    }
    Ok(())
}

/// A file of two row groups, whose bytes the format text fixes.
#[rustfmt::skip]
const PINNED: &[u8] = &[
    b'P', b'A', b'R', b'1',
    // Page: type 0, sizes 14 and 14, header of 2 values, PLAIN, RLE, RLE.
    0x15, 0x00, 0x15, 0x1c, 0x15, 0x1c, 0x2c, 0x15, 0x04, 0x15, 0x00, 0x15, 0x06, 0x15, 0x06, 0x00, 0x00,
    // Definition levels of two bytes, one packed group of 1 and 0, and the value 7.
    2, 0, 0, 0, 0x03, 0x01, 7, 0, 0, 0, 0, 0, 0, 0,
    // Page of one value: levels of two bytes and the value -1.
    0x15, 0x00, 0x15, 0x1c, 0x15, 0x1c, 0x2c, 0x15, 0x02, 0x15, 0x00, 0x15, 0x06, 0x15, 0x06, 0x00, 0x00,
    2, 0, 0, 0, 0x03, 0x01, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
    // Footer: version 1 and a schema of two elements.
    0x15, 0x02, 0x19, 0x2c,
    0x48, 6, b's', b'c', b'h', b'e', b'm', b'a', 0x15, 0x02, 0x00,
    0x15, 0x04, 0x25, 0x02, 0x18, 1, b'n', 0x00,
    // Three rows in two row groups.
    0x16, 0x06, 0x19, 0x2c,
    0x19, 0x1c, 0x26, 0x00, 0x1c, 0x15, 0x04, 0x19, 0x25, 0x00, 0x06, 0x19, 0x18, 1, b'n',
    0x15, 0x00, 0x16, 0x04, 0x16, 0x3e, 0x16, 0x3e, 0x26, 0x08, 0x00, 0x00, 0x16, 0x3e, 0x16, 0x04, 0x00,
    0x19, 0x1c, 0x26, 0x00, 0x1c, 0x15, 0x04, 0x19, 0x25, 0x00, 0x06, 0x19, 0x18, 1, b'n',
    0x15, 0x00, 0x16, 0x02, 0x16, 0x3e, 0x16, 0x3e, 0x26, 0x46, 0x00, 0x00, 0x16, 0x3e, 0x16, 0x02, 0x00,
    // One entry of metadata, and a key without a value.
    0x19, 0x2c, 0x18, 1, b'k', 0x18, 1, b'v', 0x00, 0x18, 1, b'e', 0x00,
    0x00,
    105, 0, 0, 0,
    b'P', b'A', b'R', b'1',
];

#[test]
fn the_same_input_gives_the_bytes_that_the_format_states() -> Result<(), ParquetError> {
    let fields = [FieldSpec::new("n", Physical::Int64, None)];
    let metadata = [("k", Some("v")), ("e", None)];
    let groups: &[Group<'_>] = &[
        (2, &[&[Event::Int64(7), NULL]]),
        (1, &[&[Event::Int64(-1)]]),
    ];
    // The file starts where the vector of the caller ends.
    let mut output = b"before".to_vec();
    write_into(&mut output, &fields, &metadata, groups, ROOM)?;
    let file = output
        .strip_prefix(b"before")
        .expect("the bytes before the file");
    assert_eq!(file, PINNED);
    let file = ParquetFile::open(file, WIDE)?;
    let entries: Vec<_> = file.metadata().collect();
    assert_eq!(entries, metadata);
    Ok(())
}

#[test]
fn parts_that_do_not_fit_their_column_are_refused() {
    use Event::{Bytes, Close, Int32, Int64, Open, Text};
    let item = named("element", NUMBER);
    let list = [FieldSpec::nested("l", TypeSpec::List(&item))];
    let required = [NUMBER.required()];
    let fixed = [FieldSpec::new(
        "f",
        Physical::FixedLenByteArray { width: 2 },
        None,
    )];
    let bytes = [FieldSpec::new("b", Physical::ByteArray, None)];
    let value = |event| ParquetError::WrongValue { column: 0, event };
    let rows = |rows| ParquetError::WrongRows { column: 0, rows };
    let cases: &[(&[FieldSpec<'_>], &[Event<'_>], ParquetError)] = &[
        // Another type, a width and a null that the field does not have.
        (&[NUMBER], &[Int64(1)], value(0)),
        (&fixed, &[Bytes(b"abc")], value(0)),
        (&bytes, &[Text("a")], value(0)),
        (&[TEXT], &[Bytes(b"a")], value(0)),
        (&required, &[NULL], value(0)),
        (&[NUMBER], &[Event::Null { depth: 1 }], value(0)),
        // Lists where the column has none, and values outside their list.
        (&[NUMBER], &[Open, Close], value(0)),
        (&[NUMBER], &[Close], value(0)),
        (&list, &[Int32(1)], value(0)),
        (&list, &[Open, Open], value(1)),
        (&list, &[Open, NULL], value(1)),
        (&list, &[Event::Null { depth: 1 }], value(0)),
        (&list, &[Open, Int32(1)], value(2)),
        // Another number of rows than the row group has.
        (&[NUMBER], &[], rows(0)),
        (&[NUMBER], &[Int32(1), Int32(2)], rows(2)),
    ];
    for &(fields, events, error) in cases {
        assert_eq!(write(fields, &[(1, &[events])]), Err(error), "{events:?}");
    }
}

#[test]
fn columns_of_one_field_that_disagree_are_refused() -> Result<(), ParquetError> {
    use Event::{Close, Int32, Open};
    let null = |depth| Event::Null { depth };
    let pair = [NUMBER, NUMBER];
    let item = FieldSpec::nested("element", TypeSpec::Struct(&pair));
    let fields = [FieldSpec::nested("l", TypeSpec::List(&item))];
    let first: &[Event<'_>] = &[Open, Int32(1), null(1), Close, Open, Close];
    let agreeing: &[Event<'_>] = &[Open, null(2), null(1), Close, Open, Close];
    write(&fields, &[(2, &[first, agreeing])])?;
    let others: [&[Event<'_>]; 4] = [
        // A longer list, a group that is not null, a null list and a list with an item.
        &[Open, Int32(1), null(1), null(1), Close, Open, Close],
        &[Open, Int32(1), null(2), Close, Open, Close],
        &[Open, Int32(1), null(1), Close, null(0)],
        &[Open, Int32(1), null(1), Close, Open, null(1), Close],
    ];
    for other in others {
        assert_eq!(
            write(&fields, &[(2, &[first, other])]),
            Err(ParquetError::InconsistentColumn { column: 1 }),
            "{other:?}"
        );
    }
    // The keys and the values of a map have the same entries.
    let key = named("key", NUMBER).required();
    let count = named("value", NUMBER);
    let map = [FieldSpec::nested(
        "m",
        TypeSpec::Map {
            key: &key,
            value: Some(&count),
        },
    )];
    assert_eq!(
        write(&map, &[(1, &[&[Open, Int32(1), Close], &[Open, Close]])]),
        Err(ParquetError::InconsistentColumn { column: 1 })
    );
    // Lists of two fields of the schema do not depend on each other.
    let number = named("element", NUMBER);
    let lists = [
        FieldSpec::nested("a", TypeSpec::List(&number)),
        FieldSpec::nested("b", TypeSpec::List(&number)),
    ];
    write(&lists, &[(1, &[&[Open, Int32(1), Close], &[null(0)]])])?;
    Ok(())
}

#[test]
fn a_refused_row_group_leaves_the_file_as_it_was() -> Result<(), ParquetError> {
    let fields = [NUMBER, TEXT];
    let good: [&[Event<'_>]; 2] = [&[Event::Int32(1)], &[Event::Text("a")]];
    let whole = write(&fields, &[(1, &good), (1, &good)])?;

    let mut file = Vec::new();
    let mut writer = ParquetWriter::new(&fields, &[], ROOM, &mut file)?;
    let append = |writer: &mut ParquetWriter<'_>, file: &mut Vec<u8>, columns: &[&[Event<'_>]]| {
        writer.row_group(file, 1, |group| {
            columns
                .iter()
                .try_for_each(|events| group.column(events.iter().copied()))
        })
    };
    append(&mut writer, &mut file, &good)?;
    let before = file.clone();
    let refusals: [(&[&[Event<'_>]], ParquetError); 3] = [
        (&good[..1], ParquetError::MissingColumn { column: 1 }),
        (
            &[good[0], &[Event::Int32(1)]],
            ParquetError::WrongValue {
                column: 1,
                event: 0,
            },
        ),
        (
            &[good[0], good[1], good[0]],
            ParquetError::NoColumn {
                group: 1,
                column: 2,
            },
        ),
    ];
    for (columns, error) in refusals {
        assert_eq!(append(&mut writer, &mut file, columns), Err(error));
        assert_eq!(file, before);
    }
    // A refusal stands where the caller ignores it, and for each later column.
    let error = ParquetError::WrongRows { column: 0, rows: 0 };
    let ignored = writer.row_group(&mut file, 1, |group| {
        assert_eq!(group.column([]), Err(error));
        assert_eq!(group.column(good[0].iter().copied()), Err(error));
        Ok::<_, ParquetError>(())
    });
    assert_eq!(ignored, Err(error));
    assert_eq!(file, before);
    append(&mut writer, &mut file, &good)?;
    writer.finish(&mut file)?;
    assert_eq!(file, whole);
    Ok(())
}

#[test]
fn a_schema_that_the_format_does_not_allow_is_refused() {
    let wide = |width| Physical::FixedLenByteArray { width };
    let integer = |bits| Some(Logical::Integer { bits, signed: true });
    let digits = Some(Logical::Decimal {
        precision: 1 << 31,
        scale: 0,
    });
    let no_fields = FieldSpec::nested("s", TypeSpec::Struct(&[]));
    let nullable = named("key", NUMBER);
    let null_key = FieldSpec::nested(
        "m",
        TypeSpec::Map {
            key: &nullable,
            value: None,
        },
    );
    let cases: &[(&[FieldSpec<'_>], usize)] = &[
        (&[], 0),
        (&[NUMBER, no_fields], 1),
        (&[null_key], 1),
        (&[FieldSpec::new("w", wide(0), None)], 0),
        (&[FieldSpec::new("w", wide(1 << 31), None)], 0),
        (&[FieldSpec::new("i", Physical::Int64, integer(7))], 0),
        (&[FieldSpec::new("d", Physical::ByteArray, digits)], 0),
        (&[FieldSpec::new("i", Physical::Int32, integer(64))], 0),
        (
            &[
                NUMBER,
                FieldSpec::new("d", Physical::Int64, Some(Logical::Date)),
            ],
            1,
        ),
        (&[FieldSpec::new("u", wide(15), Some(Logical::Uuid))], 0),
    ];
    for &(fields, field) in cases {
        let mut file = b"before".to_vec();
        assert_eq!(
            ParquetWriter::new(fields, &[], ROOM, &mut file).map(|_| ()),
            Err(ParquetError::InvalidType { field }),
            "{fields:?}"
        );
        assert_eq!(file, b"before");
    }
}

/// The wide limits with one of them at `value`.
fn narrowed(kind: LimitKind, value: u32) -> WriteLimits {
    let count = usize::try_from(value).unwrap_or(usize::MAX);
    let mut limits = ROOM;
    match kind {
        LimitKind::Output => limits.output_bytes = value.into(),
        LimitKind::Memory => limits.memory_bytes = count,
        LimitKind::Depth => limits.depth = count,
        LimitKind::Fields => limits.fields = count,
        LimitKind::Rows => limits.rows = value.into(),
        LimitKind::Cells => limits.cells = value.into(),
        LimitKind::Text => limits.text_bytes = value.into(),
        LimitKind::Work => limits.work = value.into(),
        // The other limits are those of a read.
        _ => {}
    }
    limits
}

#[test]
fn each_limit_admits_what_it_states_and_refuses_one_less() -> Result<(), ParquetError> {
    use Event::{Close, Open, Text};
    let word = named("element", TEXT);
    let fields = [NUMBER, FieldSpec::nested("words", TypeSpec::List(&word))];
    let groups: &[Group<'_>] = &[(
        2,
        &[
            &[Event::Int32(1), NULL],
            &[Open, Text("one"), Text("three"), Close, Open, Close],
        ],
    )];
    let attempt = |limits| {
        let mut file = Vec::new();
        write_into(
            &mut file,
            &fields,
            &[("key", Some("value"))],
            groups,
            limits,
        )
        .map(|()| file.capacity())
    };
    let size = {
        let mut file = Vec::new();
        write_into(&mut file, &fields, &[("key", Some("value"))], groups, ROOM)?;
        u32::try_from(file.len()).unwrap_or(u32::MAX)
    };
    let cases = [
        (LimitKind::Output, size),
        (LimitKind::Depth, 2),
        (LimitKind::Fields, 3),
        (LimitKind::Rows, 2),
        (LimitKind::Cells, 5),
        // The names n, words and element, the metadata, and the two words.
        (LimitKind::Text, 13 + 8 + 8),
        // Three fields, one entry, eight parts, eight bytes of text and two chunks.
        (LimitKind::Work, 3 + 1 + 8 + 8 + 2),
    ];
    for (kind, exact) in cases {
        let capacity = attempt(narrowed(kind, exact))?;
        // The vector of the caller never grows past the output that the caller allows.
        assert!(kind != LimitKind::Output || u32::try_from(capacity) == Ok(exact));
        let refusal = attempt(narrowed(kind, exact - 1));
        assert!(
            matches!(refusal, Err(ParquetError::Limit { kind: found, limit, .. })
                if found == kind && limit == u64::from(exact - 1)),
            "{kind:?}: {refusal:?}"
        );
    }
    Ok(())
}

#[test]
fn a_row_group_without_rows_takes_work_before_it_is_written() -> Result<(), ParquetError> {
    // The field takes one step and each column chunk another.
    let mut file = Vec::new();
    let limits = narrowed(LimitKind::Work, 3);
    let mut writer = ParquetWriter::new(&[NUMBER], &[], limits, &mut file)?;
    let mut empty = |file: &mut Vec<u8>| writer.row_group(file, 0, |group| group.column([]));
    empty(&mut file)?;
    empty(&mut file)?;
    let before = file.clone();
    assert!(matches!(
        empty(&mut file),
        Err(ParquetError::Limit {
            kind: LimitKind::Work,
            limit: 3,
            ..
        })
    ));
    assert_eq!(file, before);
    writer.finish(&mut file)?;
    assert_eq!(ParquetFile::open(&file, WIDE)?.row_groups(), 2);
    Ok(())
}

#[test]
fn every_output_and_memory_limit_ends_in_a_file_or_a_refusal_without_a_trace()
-> Result<(), ParquetError> {
    let fields = [NUMBER, TEXT];
    let parts: [&[Event<'_>]; 2] = [
        &[Event::Int32(1), NULL, Event::Int32(3)],
        &[Event::Text("one"), Event::Text("two"), NULL],
    ];
    let whole = write(&fields, &[(3, &parts), (3, &parts)])?;
    let run = |limits| -> Result<Vec<u8>, (ParquetError, bool)> {
        let mut file = b"before".to_vec();
        let mut writer = ParquetWriter::new(&fields, &[], limits, &mut file)
            .map_err(|error| (error, file == b"before"))?;
        for _ in 0..2 {
            let before = file.clone();
            writer
                .row_group(&mut file, 3, |group| {
                    parts
                        .iter()
                        .try_for_each(|events| group.column(events.iter().copied()))
                })
                .map_err(|error| (error, file == before))?;
        }
        let before = file.clone();
        writer
            .finish(&mut file)
            .map_err(|error| (error, file == before))?;
        Ok(file.split_off(6))
    };
    for kind in [LimitKind::Output, LimitKind::Memory] {
        let (mut refused, mut written) = (0, 0);
        for bytes in 0..4096 {
            match run(narrowed(kind, bytes)) {
                Ok(file) => {
                    assert_eq!(file, whole);
                    written += 1;
                }
                Err((
                    ParquetError::Limit {
                        kind: found, limit, ..
                    },
                    true,
                )) => {
                    assert_eq!((found, limit), (kind, u64::from(bytes)));
                    // A limit admits all that a lower one does.
                    assert_eq!(written, 0, "{kind:?} of {bytes}");
                    refused += 1;
                }
                Err(other) => panic!("{kind:?} of {bytes}: {other:?}"),
            }
        }
        assert!(refused > 0 && written > 0, "{kind:?}");
    }
    Ok(())
}

#[test]
fn the_deepest_schema_is_written_and_read() -> Result<(), ParquetError> {
    fn lists(
        field: FieldSpec<'_>,
        levels: usize,
        use_field: &mut dyn FnMut(FieldSpec<'_>) -> Result<(), ParquetError>,
    ) -> Result<(), ParquetError> {
        if levels == 0 {
            return use_field(field);
        }
        lists(
            FieldSpec::nested("element", TypeSpec::List(&field)),
            levels - 1,
            use_field,
        )
    }
    let limits = WriteLimits {
        depth: usize::MAX,
        ..ROOM
    };
    let mut events = vec![Event::Open; MAX_DEPTH - 1];
    events.extend([
        Event::Int32(5),
        Event::Null {
            depth: MAX_DEPTH - 1,
        },
    ]);
    events.extend(vec![Event::Close; MAX_DEPTH - 1]);
    lists(named("element", NUMBER), MAX_DEPTH - 1, &mut |field| {
        let mut file = Vec::new();
        write_into(&mut file, &[field], &[], &[(1, &[&events])], limits)?;
        let mut file = ParquetFile::open(
            &file,
            Limits {
                depth: MAX_DEPTH,
                ..WIDE
            },
        )?;
        let read: Result<Vec<_>, _> = file.column(0, 0)?.collect();
        assert_eq!(read?, events);
        Ok(())
    })?;
    lists(named("element", NUMBER), MAX_DEPTH, &mut |field| {
        assert!(matches!(
            ParquetWriter::new(&[field], &[], limits, &mut Vec::new()),
            Err(ParquetError::Limit {
                kind: LimitKind::Depth,
                limit: 64,
                ..
            })
        ));
        Ok(())
    })
}

#[test]
fn a_name_that_the_format_fixes_is_required() {
    let word = TEXT.required();
    let (key, value) = (named("key", word), named("value", word));
    let map = |key, value| [NUMBER, FieldSpec::nested("m", TypeSpec::Map { key, value })];
    let cases = [
        (
            [NUMBER, FieldSpec::nested("l", TypeSpec::List(&word))],
            2,
            "element",
        ),
        (map(&word, Some(&value)), 2, "key"),
        (map(&key, Some(&word)), 3, "value"),
    ];
    for (fields, field, name) in cases {
        let mut file = Vec::new();
        assert_eq!(
            ParquetWriter::new(&fields, &[], ROOM, &mut file).map(|_| ()),
            Err(ParquetError::WrongName { field, name })
        );
        assert_eq!(file, b"");
    }
}

#[test]
fn a_slot_is_admitted_before_its_value_is_copied() {
    let text = "a".repeat(4096);
    let limits = WriteLimits {
        cells: 0,
        memory_bytes: 1024,
        ..ROOM
    };
    let result = write_into(
        &mut Vec::new(),
        &[TEXT],
        &[],
        &[(1, &[&[Event::Text(&text)]])],
        limits,
    );
    assert!(matches!(
        result,
        Err(ParquetError::Limit {
            kind: LimitKind::Cells,
            limit: 0,
            ..
        })
    ));
}

#[test]
fn a_part_that_does_not_fit_is_refused_before_a_full_limit_of_slots() {
    use Event::{Close, Int32, Null, Open};
    let limits = WriteLimits { cells: 1, ..ROOM };
    let wrong = ParquetError::WrongValue {
        column: 0,
        event: 1,
    };
    for (field, event) in [
        (NUMBER.required(), NULL),
        (NUMBER, Null { depth: 1 }),
        (NUMBER, Open),
        (NUMBER, Close),
    ] {
        let events = [Int32(1), event];
        let result = write_into(&mut Vec::new(), &[field], &[], &[(2, &[&events])], limits);
        assert_eq!(result, Err(wrong), "{event:?}");
    }
}

#[test]
fn a_file_without_rows_or_row_groups_has_its_schema() -> Result<(), ParquetError> {
    let groups: [&[Group<'_>]; 2] = [&[], &[(0, &[&[], &[]])]];
    for groups in groups {
        let file = write(&[NUMBER, TEXT], groups)?;
        let mut file = ParquetFile::open(&file, WIDE)?;
        assert_eq!((file.rows(), file.row_groups()), (0, groups.len()));
        assert_eq!(schema(&file), ["n Int32?", "t ByteArray:String?"]);
        for group in 0..file.row_groups() {
            assert_eq!(column(&mut file, group, 1)?, "");
        }
    }
    Ok(())
}

/// What the format asks of a writer beside the logical type, which a reader can pass over.
#[test]
fn the_older_annotations_are_written_as_the_format_states() -> Result<(), ParquetError> {
    let local = Some(Logical::Timestamp {
        unit: TimeUnit::Millisecond,
        utc: false,
    });
    let price = Some(Logical::Decimal {
        precision: 9,
        scale: 2,
    });
    let cases: [(FieldSpec<'_>, &[u8]); 2] = [
        // `INT64`, optional, `v`, `TIMESTAMP_MILLIS` and a timestamp in milliseconds, not UTC.
        (
            FieldSpec::new("v", Physical::Int64, local),
            &[
                0x15, 4, 0x25, 2, 0x18, 1, b'v', 0x25, 18, 0x4c, 0x8c, 0x12, 0x1c, 0x1c, 0, 0, 0,
                0, 0,
            ],
        ),
        // `INT32`, optional, `v`, `DECIMAL`, scale and precision, and both again in the type.
        (
            FieldSpec::new("v", Physical::Int32, price),
            &[
                0x15, 2, 0x25, 2, 0x18, 1, b'v', 0x25, 10, 0x15, 4, 0x15, 18, 0x2c, 0x5c, 0x15, 4,
                0x15, 18, 0, 0, 0,
            ],
        ),
    ];
    for (field, element) in cases {
        let file = write(&[field], &[])?;
        assert!(
            file.windows(element.len()).any(|bytes| bytes == element),
            "{file:?}"
        );
    }
    Ok(())
}
