// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Rules and refusals for footers that no available writer makes: the list and map shapes
//! of older writers, types outside the format and pages that are not data pages. The
//! footers are coded here from `parquet.thrift` and the compact protocol.

#![forbid(unsafe_code)]

mod common;
#[path = "common/text.rs"]
mod text;

use common::WIDE;
use text::{column, schema};
use thin_rust_parquet::{Event, LimitKind, Limits, ParquetError, ParquetFile};

/// A value of the compact protocol.
#[derive(Clone)]
enum Value {
    I32(i32),
    I64(i64),
    Bytes(Vec<u8>),
    Structure(Vec<(i16, Value)>),
    /// A true boolean, which the header of its field holds.
    True,
    List(Vec<Value>),
}

use Value::{Bytes, I32, I64, List, Structure, True};

impl Value {
    const fn kind(&self) -> u8 {
        match self {
            True => 1,
            I32(_) => 5,
            I64(_) => 6,
            Bytes(_) => 8,
            List(_) => 9,
            Structure(_) => 12,
        }
    }

    fn write(&self, out: &mut Vec<u8>) {
        match self {
            True => {}
            I32(value) => varint(out, zigzag(i64::from(*value))),
            I64(value) => varint(out, zigzag(*value)),
            Bytes(bytes) => {
                varint(out, bytes.len() as u64);
                out.extend_from_slice(bytes);
            }
            Structure(fields) => {
                let mut last = 0;
                for (id, value) in fields {
                    let delta = u8::try_from(id - last)
                        .ok()
                        .filter(|delta| (1..16).contains(delta));
                    if let Some(delta) = delta {
                        out.push((delta << 4) | value.kind());
                    } else {
                        out.push(value.kind());
                        varint(out, zigzag(i64::from(*id)));
                    }
                    last = *id;
                    value.write(out);
                }
                out.push(0);
            }
            List(items) => {
                let kind = items.first().map_or(12, Value::kind);
                if let Some(count) = u8::try_from(items.len()).ok().filter(|&count| count < 15) {
                    out.push((count << 4) | kind);
                } else {
                    out.push(0xf0 | kind);
                    varint(out, items.len() as u64);
                }
                for item in items {
                    item.write(out);
                }
            }
        }
    }
}

fn zigzag(value: i64) -> u64 {
    ((value << 1) ^ (value >> 63)).cast_unsigned()
}

fn varint(out: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        out.push(value.to_le_bytes()[0] | 0x80);
        value >>= 7;
    }
    out.push(value.to_le_bytes()[0]);
}

const REQUIRED: i32 = 0;
const OPTIONAL: i32 = 1;
const REPEATED: i32 = 2;

fn text_of(name: &str) -> Value {
    Bytes(name.as_bytes().to_vec())
}

/// A primitive element, with further fields after its name.
fn leaf(physical: i32, repetition: i32, name: &str, more: &[(i16, Value)]) -> Value {
    let mut fields = vec![(1, I32(physical)), (3, I32(repetition)), (4, text_of(name))];
    fields.extend_from_slice(more);
    Structure(fields)
}

/// A group element with `children` elements after it.
fn group(repetition: i32, name: &str, children: i32, converted: Option<i32>) -> Value {
    let mut fields = vec![(3, I32(repetition)), (4, text_of(name)), (5, I32(children))];
    fields.extend(converted.map(|converted| (6, I32(converted))));
    Structure(fields)
}

const LIST: Option<i32> = Some(3);

/// A file with the elements of `elements` below its root, which has `fields` of them,
/// with `pages` from its fifth byte and with the row groups of `groups`.
fn file(fields: i32, elements: Vec<Value>, pages: &[u8], rows: i64, groups: Vec<Value>) -> Vec<u8> {
    let mut schema = vec![Structure(vec![(4, text_of("root")), (5, I32(fields))])];
    schema.extend(elements);
    let footer = Structure(vec![
        (1, I32(2)),
        (2, List(schema)),
        (3, I64(rows)),
        (4, List(groups)),
    ]);
    sealed(pages, &footer)
}

/// A file of `pages` and `footer`, with its length and the magic numbers.
fn sealed(pages: &[u8], footer: &Value) -> Vec<u8> {
    let mut out = b"PAR1".to_vec();
    out.extend_from_slice(pages);
    let start = out.len();
    footer.write(&mut out);
    let length = u32::try_from(out.len() - start).unwrap_or(u32::MAX);
    out.extend_from_slice(&length.to_le_bytes());
    out.extend_from_slice(b"PAR1");
    out
}

fn schema_file(fields: i32, elements: Vec<Value>) -> Vec<u8> {
    file(fields, elements, &[], 0, Vec::new())
}

#[test]
fn the_list_and_map_shapes_of_older_writers_are_resolved() -> Result<(), ParquetError> {
    let number = |repetition, name| leaf(1, repetition, name, &[]);
    let elements = vec![
        // A repeated value directly below the list.
        group(OPTIONAL, "a", 1, LIST),
        number(REPEATED, "element"),
        // A repeated group of one field that is named for the item.
        group(OPTIONAL, "b", 1, LIST),
        group(REPEATED, "array", 1, None),
        number(REQUIRED, "x"),
        group(OPTIONAL, "c", 1, LIST),
        group(REPEATED, "c_tuple", 1, None),
        number(REQUIRED, "x"),
        // A repeated group of two fields.
        group(REQUIRED, "d", 1, LIST),
        group(REPEATED, "pairs", 2, None),
        number(REQUIRED, "x"),
        number(OPTIONAL, "y"),
        // The three levels of the format under other names.
        group(REQUIRED, "e", 1, LIST),
        group(REPEATED, "bag", 1, None),
        number(OPTIONAL, "item"),
        // A repeated group whose only field is repeated is itself the item.
        group(OPTIONAL, "h", 1, LIST),
        group(REPEATED, "bag", 1, None),
        number(REPEATED, "x"),
        // A repeated field without an annotation.
        number(REPEATED, "f"),
        // A map under its older annotation.
        group(OPTIONAL, "g", 1, Some(2)),
        group(REPEATED, "map", 2, None),
        number(REQUIRED, "str"),
        number(OPTIONAL, "num"),
    ];
    let bytes = schema_file(8, elements);
    assert_eq!(
        schema(&ParquetFile::open(&bytes, WIDE)?),
        [
            "a list<Int32>?",
            "b list<struct<x:Int32>>?",
            "c list<struct<x:Int32>>?",
            "d list<struct<x:Int32,y:Int32?>>",
            "e list<Int32?>",
            "h list<struct<x:list<Int32>>>?",
            "f list<Int32>",
            "g map<Int32,Int32?>?",
        ]
    );
    Ok(())
}

#[test]
fn the_older_annotations_give_their_logical_types() -> Result<(), ParquetError> {
    let converted = |number| (6, I32(number));
    let elements = vec![
        leaf(2, REQUIRED, "a", &[converted(14)]),
        leaf(2, REQUIRED, "b", &[converted(10)]),
        leaf(2, REQUIRED, "c", &[converted(5), (7, I32(2)), (8, I32(18))]),
        leaf(1, REQUIRED, "d", &[converted(7)]),
    ];
    let bytes = schema_file(4, elements);
    assert_eq!(
        schema(&ParquetFile::open(&bytes, WIDE)?),
        [
            "a Int64:Integer { bits: 64, signed: false }",
            "b Int64:Timestamp { unit: Microsecond, utc: true }",
            "c Int64:decimal(18,2)",
            "d Int32:Time { unit: Millisecond, utc: true }",
        ]
    );
    Ok(())
}

fn open(bytes: &[u8]) -> Result<(), ParquetError> {
    ParquetFile::open(bytes, WIDE).map(|_| ())
}

#[test]
fn a_type_outside_the_format_is_refused() {
    let logical = |member| (10, Structure(vec![(member, Structure(Vec::new()))]));
    // Member 1 of the union is a string, and member 9 is not used.
    for element in [
        leaf(8, REQUIRED, "a", &[]),
        leaf(1, REQUIRED, "a", &[(6, I32(99))]),
        leaf(1, REQUIRED, "a", &[logical(9)]),
    ] {
        assert_eq!(
            open(&schema_file(1, vec![element])),
            Err(ParquetError::UnknownType { field: 1 })
        );
    }
    let decimal = [(6, I32(5)), (8, I32(10))];
    // The precision is stated without the scale, which a logical type requires.
    let unscaled = Structure(vec![(5, Structure(vec![(2, I32(5))]))]);
    for elements in [
        vec![leaf(1, REQUIRED, "a", &[logical(1)])],
        vec![leaf(1, REQUIRED, "a", &decimal)],
        vec![leaf(1, REQUIRED, "a", &[(10, unscaled)])],
        vec![leaf(7, REQUIRED, "a", &[])],
        vec![Structure(vec![(3, I32(REQUIRED)), (4, text_of("a"))])],
        vec![
            group(REQUIRED, "a", 2, LIST),
            leaf(1, REPEATED, "x", &[]),
            leaf(1, REPEATED, "y", &[]),
        ],
    ] {
        assert_eq!(
            open(&schema_file(1, elements)),
            Err(ParquetError::InvalidType { field: 1 })
        );
    }
}

#[test]
fn a_name_that_is_not_text_and_a_field_stated_twice_are_refused() {
    let unreadable = Structure(vec![
        (1, I32(1)),
        (3, I32(REQUIRED)),
        (4, Bytes(vec![0xff])),
    ]);
    assert!(matches!(
        open(&schema_file(1, vec![unreadable])),
        Err(ParquetError::InvalidText { .. })
    ));
    let twice = leaf(1, REQUIRED, "a", &[(4, text_of("b"))]);
    assert!(matches!(
        open(&schema_file(1, vec![twice])),
        Err(ParquetError::MalformedMetadata { .. })
    ));
}

#[test]
fn nesting_beyond_what_the_reader_follows_is_refused_whatever_the_caller_allows() {
    let mut elements = vec![group(REQUIRED, "a", 1, None); 64];
    elements.push(leaf(1, REQUIRED, "a", &[]));
    let limits = Limits {
        depth: 1000,
        ..WIDE
    };
    assert!(matches!(
        ParquetFile::open(&schema_file(1, elements), limits),
        Err(ParquetError::Limit {
            kind: LimitKind::Depth,
            limit: 64,
            ..
        })
    ));
}

/// A file of one column `a` whose only chunk is `page` and holds `slots` values.
fn page_file(
    physical: i32,
    repetition: i32,
    converted: &[(i16, Value)],
    page: &[u8],
    slots: i64,
    more: &[(i16, Value)],
) -> Vec<u8> {
    let length = i64::try_from(page.len()).unwrap_or(i64::MAX);
    let metadata = Structure(vec![
        (1, I32(physical)),
        (4, I32(0)),
        (5, I64(slots)),
        (7, I64(length)),
        (9, I64(4)),
    ]);
    let mut chunk = more.to_vec();
    chunk.push((3, metadata));
    let group = Structure(vec![(1, List(vec![Structure(chunk)])), (3, I64(slots))]);
    let element = leaf(physical, repetition, "a", converted);
    file(1, vec![element], page, slots, vec![group])
}

/// A file of one list column `a` of 32-bit integers. It states `rows`, and its only group
/// states `group_rows` and holds `slots` slots in `pages`.
fn list_file(rows: i64, group_rows: i64, slots: i64, pages: &[u8]) -> Vec<u8> {
    rows_file(REPEATED, [rows, group_rows, slots], pages)
}

/// The same for a column of `repetition`, with the rows, the rows of the group and the slots.
fn rows_file(repetition: i32, [rows, group_rows, slots]: [i64; 3], pages: &[u8]) -> Vec<u8> {
    let metadata = Structure(vec![
        (1, I32(1)),
        (4, I32(0)),
        (5, I64(slots)),
        (7, I64(i64::try_from(pages.len()).unwrap_or(i64::MAX))),
        (9, I64(4)),
    ]);
    let chunk = Structure(vec![(3, metadata)]);
    let group = Structure(vec![(1, List(vec![chunk])), (3, I64(group_rows))]);
    file(
        1,
        vec![leaf(1, repetition, "a", &[])],
        pages,
        rows,
        vec![group],
    )
}

/// A page of the kind `kind` whose data header states one `PLAIN` slot and the encoding
/// `levels` for its levels.
fn page(kind: i32, levels: i32, body: &[u8]) -> Vec<u8> {
    page_of(1, kind, levels, body)
}

fn page_of(slots: i32, kind: i32, levels: i32, body: &[u8]) -> Vec<u8> {
    let size = i32::try_from(body.len()).unwrap_or(i32::MAX);
    let data = Structure(vec![
        (1, I32(slots)),
        (2, I32(0)),
        (3, I32(levels)),
        (4, I32(levels)),
    ]);
    let mut out = Vec::new();
    Structure(vec![
        (1, I32(kind)),
        (2, I32(size)),
        (3, I32(size)),
        (5, data),
    ])
    .write(&mut out);
    out.extend_from_slice(body);
    out
}

fn first(bytes: &[u8]) -> Result<String, ParquetError> {
    column(&mut ParquetFile::open(bytes, WIDE)?, 0, 0)
}

#[test]
fn a_page_that_is_not_read_is_refused_by_name() {
    let data = page(0, 3, &7_i32.to_le_bytes());
    assert_eq!(
        first(&page_file(1, REQUIRED, &[], &data, 1, &[])),
        Ok("7".to_owned())
    );
    let index = page(1, 3, &[]);
    assert!(matches!(
        first(&page_file(1, REQUIRED, &[], &index, 1, &[])),
        Err(ParquetError::UnsupportedPage { kind: 1, .. })
    ));
    let packed = page(0, 4, &[1, 7, 0, 0, 0]);
    assert_eq!(
        first(&page_file(1, OPTIONAL, &[], &packed, 1, &[])),
        Err(ParquetError::UnsupportedEncoding {
            column: 0,
            encoding: 4
        })
    );
    let elsewhere = [(1, text_of("other.parquet"))];
    assert!(matches!(
        first(&page_file(1, REQUIRED, &[], &data, 1, &elsewhere)),
        Err(ParquetError::ExternalData { .. })
    ));
}

#[test]
fn a_page_with_other_values_than_its_header_states_is_refused() {
    let long = page(0, 3, &[7, 0, 0, 0, 8, 0, 0, 0]);
    let short = page(0, 3, &[7, 0]);
    for body in [long, short] {
        assert!(matches!(
            first(&page_file(1, REQUIRED, &[], &body, 1, &[])),
            Err(ParquetError::InvalidPage { .. })
        ));
    }
    let string = [(6, I32(0))];
    let body = page(0, 3, &[1, 0, 0, 0, 0xff]);
    assert!(matches!(
        first(&page_file(6, REQUIRED, &string, &body, 1, &[])),
        // The page starts at byte 4, and the text is its last byte.
        Err(ParquetError::InvalidText { offset }) if offset == 4 + body.len() - 1
    ));
    // A limit that the text passes states the same position.
    let body = page(0, 3, &[1, 0, 0, 0, b'x']);
    let bytes = page_file(6, REQUIRED, &string, &body, 1, &[]);
    let refusal = |narrow: fn(&mut Limits, u64)| {
        (0..1000).rev().find_map(|value| {
            let mut limits = WIDE;
            narrow(&mut limits, value);
            let mut file = ParquetFile::open(&bytes, limits).ok()?;
            column(&mut file, 0, 0).err()
        })
    };
    let text = refusal(|limits, value| limits.text_bytes = value);
    let work = refusal(|limits, value| limits.work = value);
    for (error, expected) in [(text, LimitKind::Text), (work, LimitKind::Work)] {
        assert!(
            matches!(error, Some(ParquetError::Limit { kind, offset, .. })
                if kind == expected && offset == 4 + body.len() - 1),
            "{error:?}"
        );
    }
}

#[test]
fn a_map_key_is_required_and_a_map_value_is_not_repeated() {
    for (key, value) in [
        (OPTIONAL, REQUIRED),
        (REPEATED, REQUIRED),
        (REQUIRED, REPEATED),
    ] {
        let elements = vec![
            group(OPTIONAL, "a", 1, Some(1)),
            group(REPEATED, "key_value", 2, None),
            leaf(1, key, "key", &[]),
            leaf(1, value, "value", &[]),
        ];
        assert!(matches!(
            open(&schema_file(1, elements)),
            Err(ParquetError::InvalidType { .. })
        ));
    }
}

#[test]
fn a_list_or_a_map_is_not_repeated_and_the_root_has_a_name() {
    for annotation in [1, 2, 3] {
        let elements = vec![
            group(REPEATED, "a", 1, Some(annotation)),
            group(REPEATED, "entry", 1, None),
            leaf(1, REQUIRED, "key", &[]),
        ];
        assert_eq!(
            open(&schema_file(1, elements)),
            Err(ParquetError::InvalidType { field: 1 })
        );
    }
    let footer = Structure(vec![
        (1, I32(2)),
        (2, List(vec![Structure(vec![(5, I32(0))])])),
        (3, I64(0)),
        (4, List(Vec::new())),
    ]);
    assert_eq!(
        open(&sealed(&[], &footer)),
        Err(ParquetError::InvalidType { field: 0 })
    );
}

#[test]
fn a_decimal_has_no_more_digits_than_its_bytes_hold() {
    // 4 721 bytes hold 11 368 digits: 37 767 bits by the logarithm of 2 is 11 368.9999.
    let decimal = |precision| {
        leaf(
            7,
            REQUIRED,
            "a",
            &[(2, I32(4721)), (6, I32(5)), (8, I32(precision))],
        )
    };
    assert_eq!(open(&schema_file(1, vec![decimal(11_368)])), Ok(()));
    assert_eq!(
        open(&schema_file(1, vec![decimal(11_369)])),
        Err(ParquetError::InvalidType { field: 1 })
    );
}

#[test]
fn a_time_has_one_unit() {
    let member = |id| (id, Structure(Vec::new()));
    let time = |units| {
        let time = Structure(vec![(1, True), (2, Structure(units))]);
        leaf(1, REQUIRED, "a", &[(10, Structure(vec![(7, time)]))])
    };
    assert_eq!(open(&schema_file(1, vec![time(vec![member(1)])])), Ok(()));
    assert_eq!(
        open(&schema_file(1, vec![time(vec![member(1), member(3)])])),
        Err(ParquetError::InvalidType { field: 1 })
    );
}

#[test]
fn the_limit_of_fields_is_applied_before_the_schema_is_reserved() {
    let elements = vec![leaf(1, REQUIRED, "a", &[]), leaf(1, REQUIRED, "b", &[])];
    let limits = Limits {
        fields: 1,
        memory_bytes: 0,
        ..WIDE
    };
    assert!(matches!(
        ParquetFile::open(&schema_file(2, elements), limits),
        Err(ParquetError::Limit {
            kind: LimitKind::Fields,
            ..
        })
    ));
}

/// A page of version 2 with the slots, nulls and rows of `counts`, its level sections
/// without lengths and `values` 32-bit integers.
fn page2(counts: [i32; 3], repetition: &[u8], definition: &[u8], values: i32) -> Vec<u8> {
    let [slots, nulls, rows] = counts;
    let mut body = [repetition, definition].concat();
    for value in 0..values {
        body.extend_from_slice(&value.to_le_bytes());
    }
    let length = |bytes: &[u8]| I32(i32::try_from(bytes.len()).unwrap_or(i32::MAX));
    let data = Structure(vec![
        (1, I32(slots)),
        (2, I32(nulls)),
        (3, I32(rows)),
        (4, I32(0)),
        (5, length(definition)),
        (6, length(repetition)),
    ]);
    let size = length(&body);
    let mut out = Vec::new();
    Structure(vec![(1, I32(3)), (2, size.clone()), (3, size), (8, data)]).write(&mut out);
    out.extend(body);
    out
}

#[test]
fn a_page_of_version_2_has_the_rows_and_no_fewer_nulls_than_it_states() {
    let read = |page: &[u8]| first(&page_file(1, OPTIONAL, &[], page, 2, &[]));
    // A run of one defined slot and a run of one null.
    let definition = [2, 1, 2, 0];
    // pyarrow can state fewer nulls than the levels give.
    for nulls in [1, 0] {
        assert_eq!(
            read(&page2([2, nulls, 2], &[], &definition, 1)),
            Ok("0 _0".to_owned())
        );
    }
    for (nulls, rows) in [(2, 2), (3, 2), (-1, 2), (1, 1), (1, 3), (1, -1)] {
        let refusal = read(&page2([2, nulls, rows], &[], &definition, 1));
        assert!(
            matches!(refusal, Err(ParquetError::InvalidPage { .. })),
            "{nulls} nulls, {rows} rows: {refusal:?}"
        );
    }
}

#[test]
fn a_page_of_version_2_starts_at_the_start_of_a_row() {
    // One row with a list of two values, and its second value in a page of its own. A run
    // of one level is its length shifted by one and then the level.
    let file_of = |pages: Vec<u8>| list_file(1, 1, 2, &pages);
    let whole = page2([2, 0, 1], &[2, 0, 2, 1], &[4, 1], 2);
    assert_eq!(first(&file_of(whole)), Ok("[ 0 1 ]".to_owned()));
    let split = [
        page2([1, 0, 1], &[2, 0], &[2, 1], 1),
        page2([1, 0, 0], &[2, 1], &[2, 1], 1),
    ]
    .concat();
    assert!(matches!(
        first(&file_of(split)),
        Err(ParquetError::InvalidPage { .. })
    ));
    // A page of version 1 can continue a row of a page of its version, and not one of a
    // page of version 2, whether or not an empty page lies between them.
    let old = |repetition: u8, value: i32| {
        let run = |level: u8| [2, 0, 0, 0, 2, level];
        let value = value.to_le_bytes();
        page(0, 3, &[&run(repetition)[..], &run(1), &value].concat())
    };
    let new = page2([1, 0, 1], &[2, 0], &[2, 1], 1);
    let empty = page_of(0, 0, 3, &[0; 8]);
    for pages in [
        vec![old(0, 7), old(1, 8)],
        vec![old(0, 7), empty.clone(), old(1, 8)],
    ] {
        assert_eq!(first(&file_of(pages.concat())), Ok("[ 7 8 ]".to_owned()));
    }
    for pages in [vec![new.clone(), old(1, 8)], vec![new, empty, old(1, 8)]] {
        assert!(matches!(
            first(&file_of(pages.concat())),
            Err(ParquetError::InvalidPage { .. })
        ));
    }
}

#[test]
fn nothing_but_an_empty_page_follows_the_last_slot() {
    let value = page(0, 3, &7_i32.to_le_bytes());
    let empty = page2([0, 0, 0], &[], &[], 0);
    let ended = [value.clone(), empty].concat();
    assert_eq!(
        first(&page_file(1, REQUIRED, &[], &ended, 1, &[])),
        Ok("7".to_owned())
    );
    let two = [value.clone(), value].concat();
    assert!(matches!(
        first(&page_file(1, REQUIRED, &[], &two, 1, &[])),
        Err(ParquetError::InvalidPage { .. })
    ));
}

#[test]
fn a_run_of_nothing_and_a_run_beyond_the_slots_are_refused() {
    // Definition levels with their length, and then the value.
    let with_value = |levels: &[u8]| {
        let mut body = u32::try_from(levels.len())
            .unwrap_or(0)
            .to_le_bytes()
            .to_vec();
        body.extend_from_slice(levels);
        body.extend_from_slice(&7_i32.to_le_bytes());
        page_file(1, OPTIONAL, &[], &page(0, 3, &body), 1, &[])
    };
    assert_eq!(first(&with_value(&[2, 1])), Ok("7".to_owned()));
    // Runs of no value, a run of two levels for one slot and a second run.
    for levels in [&[0, 0, 2, 1][..], &[1, 2, 1], &[4, 1], &[2, 1, 2, 1]] {
        assert!(
            matches!(
                first(&with_value(levels)),
                Err(ParquetError::InvalidPage { .. })
            ),
            "{levels:?}"
        );
    }
}

#[test]
fn booleans_in_runs_end_where_their_slots_do() {
    // The encoding of the values is `RLE`, which is 3.
    let booleans = |body: &[u8]| {
        let size = I32(i32::try_from(body.len()).unwrap_or(i32::MAX));
        let data = Structure(vec![(1, I32(1)), (2, I32(3)), (3, I32(3)), (4, I32(3))]);
        let mut out = Vec::new();
        Structure(vec![(1, I32(0)), (2, size.clone()), (3, size), (5, data)]).write(&mut out);
        out.extend_from_slice(body);
        first(&page_file(0, REQUIRED, &[], &out, 1, &[]))
    };
    assert_eq!(booleans(&[2, 0, 0, 0, 2, 1]), Ok("true".to_owned()));
    for body in [&[2, 0, 0, 0, 2, 1, 0xff][..], &[2, 0, 0, 0, 4, 1]] {
        assert!(matches!(
            booleans(body),
            Err(ParquetError::InvalidPage { .. })
        ));
    }
}

#[test]
fn a_refusal_ends_the_parts_of_its_reader() -> Result<(), ParquetError> {
    let short = page_file(1, REQUIRED, &[], &page(0, 3, &[7, 0]), 1, &[]);
    let mut file = ParquetFile::open(&short, WIDE)?;
    let mut parts = file.column(0, 0)?;
    assert!(matches!(
        parts.next(),
        Some(Err(ParquetError::InvalidPage { .. }))
    ));
    assert_eq!(parts.next(), None);

    // The second of three values is cut, after one that is given.
    let cut = page_of(3, 0, 3, &[7, 0, 0, 0, 8, 0]);
    let cut = page_file(1, REQUIRED, &[], &cut, 3, &[]);
    let mut file = ParquetFile::open(&cut, WIDE)?;
    let mut parts = file.column(0, 0)?;
    assert_eq!(parts.next(), Some(Ok(Event::Int32(7))));
    assert!(matches!(
        parts.next(),
        Some(Err(ParquetError::InvalidPage { .. }))
    ));
    assert_eq!(parts.next(), None);
    Ok(())
}

#[test]
fn every_cut_of_a_page_is_refused_where_the_footer_agrees() {
    let first_version = page(0, 3, &[2, 0, 0, 0, 2, 1, 7, 0, 0, 0]);
    let second_version = page2([1, 0, 1], &[], &[2, 1], 1);
    for page in [first_version, second_version] {
        let read = |length| first(&page_file(1, OPTIONAL, &[], &page[..length], 1, &[]));
        assert!(read(page.len()).is_ok());
        for length in 0..page.len() {
            assert!(read(length).is_err(), "cut at {length}");
        }
    }
}

#[test]
fn a_column_that_is_always_null_has_no_value() {
    let unknown = [(10, Structure(vec![(11, Structure(Vec::new()))]))];
    let read = |body: &[u8]| first(&page_file(1, OPTIONAL, &unknown, &page(0, 3, body), 1, &[]));
    assert_eq!(read(&[2, 0, 0, 0, 2, 0]), Ok("_0".to_owned()));
    assert!(matches!(
        read(&[2, 0, 0, 0, 2, 1, 7, 0, 0, 0]),
        Err(ParquetError::InvalidPage { .. })
    ));
}

#[test]
fn a_field_of_another_type_does_not_state_an_encrypted_column() {
    let data = page(0, 3, &7_i32.to_le_bytes());
    let read = |more| first(&page_file(1, REQUIRED, &[], &data, 1, &[more]));
    assert!(matches!(
        read((9, Bytes(vec![0]))),
        Err(ParquetError::Encrypted { .. })
    ));
    for id in [8, 9] {
        assert!(matches!(
            read((id, I32(1))),
            Err(ParquetError::MalformedMetadata { .. })
        ));
    }
}

#[test]
fn the_work_of_a_file_is_what_its_limit_states() {
    let data = page(0, 3, &7_i32.to_le_bytes());
    let bytes = page_file(1, REQUIRED, &[], &data, 1, &[]);
    let read = |work| {
        let mut file = ParquetFile::open(&bytes, Limits { work, ..WIDE })?;
        column(&mut file, 0, 0)
    };
    // The footer has 4 fields. Its schema has 2 elements of 5 fields, and its row groups
    // have 2 elements and 8 fields; both lists count twice. Then there is one field on the
    // path to the column, 8 fields in the header of its page and one slot.
    let work = 4 + 2 * (2 + 5 + 2 + 8) + 1 + 8 + 1;
    assert_eq!(read(work), Ok("7".to_owned()));
    assert!(matches!(
        read(work - 1),
        Err(ParquetError::Limit {
            kind: LimitKind::Work,
            ..
        })
    ));
}

#[test]
fn a_column_is_opened_without_passing_the_columns_before_it() -> Result<(), ParquetError> {
    // Opening the last column takes one step of work, however many columns there are.
    let elements = vec![leaf(1, REQUIRED, "a", &[]); 200];
    let chunk = Structure(vec![(
        3,
        Structure(vec![
            (1, I32(1)),
            (4, I32(0)),
            (5, I64(0)),
            (7, I64(0)),
            (9, I64(4)),
        ]),
    )]);
    let rows = Structure(vec![(1, List(vec![chunk; 200])), (3, I64(0))]);
    let bytes = file(200, elements, &[], 0, vec![rows]);
    // The footer: 4 fields, 201 elements of 602 fields, one group of 2 fields and 200
    // chunks of 6 fields.
    let footer = 4 + 2 * (201 + 602 + 1 + 2 + 200 + 1200);
    let limits = Limits {
        work: footer + 1,
        ..WIDE
    };
    let mut file = ParquetFile::open(&bytes, limits)?;
    assert_eq!(column(&mut file, 0, 199), Ok(String::new()));
    assert!(matches!(
        file.column(0, 0),
        Err(ParquetError::Limit {
            kind: LimitKind::Work,
            ..
        })
    ));
    Ok(())
}

#[test]
fn the_rows_of_a_file_its_groups_and_its_columns_agree() {
    let whole = page2([2, 0, 1], &[2, 0, 2, 1], &[4, 1], 2);
    assert_eq!(first(&list_file(1, 1, 2, &whole)), Ok("[ 0 1 ]".to_owned()));
    // A column without lists has one row for each slot.
    let flat = page_of(2, 0, 3, &[7, 0, 0, 0, 8, 0, 0, 0]);
    let flat = |rows| first(&rows_file(REQUIRED, [rows, rows, 2], &flat));
    assert_eq!(flat(2), Ok("7 8".to_owned()));
    for rows in [1, 3] {
        assert!(matches!(flat(rows), Err(ParquetError::InvalidPage { .. })));
    }
    assert!(matches!(
        open(&list_file(2, 1, 2, &whole)),
        Err(ParquetError::MalformedMetadata { .. })
    ));
    // The chunk ends before the rows of its group, or goes beyond them.
    for rows in [2, 0] {
        assert!(matches!(
            first(&list_file(rows, rows, 2, &whole)),
            Err(ParquetError::InvalidPage { .. })
        ));
    }
}

#[test]
fn a_level_beyond_the_schema_and_an_item_of_no_open_list_are_refused() {
    // Two bits hold the definition levels 0 to 2 of an optional list of required items.
    let levels = |repetition: [u8; 2], definition: [u8; 2], rows: i64| {
        let mut body = Vec::new();
        for run in [repetition, definition] {
            body.extend_from_slice(&[2, 0, 0, 0]);
            body.extend_from_slice(&run);
        }
        body.extend_from_slice(&7_i32.to_le_bytes());
        let elements = vec![group(OPTIONAL, "a", 1, LIST), leaf(1, REPEATED, "x", &[])];
        let page = page(0, 3, &body);
        let metadata = Structure(vec![
            (1, I32(1)),
            (4, I32(0)),
            (5, I64(1)),
            (7, I64(i64::try_from(page.len()).unwrap_or(i64::MAX))),
            (9, I64(4)),
        ]);
        let chunk = Structure(vec![(3, metadata)]);
        let only = Structure(vec![(1, List(vec![chunk])), (3, I64(rows))]);
        first(&file(1, elements, &page, rows, vec![only]))
    };
    assert_eq!(levels([2, 0], [2, 2], 1), Ok("[ 7 ]".to_owned()));
    // The item starts no row, so a file of no rows leaves only the list to refuse it.
    for (repetition, definition, rows) in [([2, 0], [2, 3], 1), ([2, 1], [2, 2], 0)] {
        assert!(matches!(
            levels(repetition, definition, rows),
            Err(ParquetError::InvalidPage { .. })
        ));
    }
}

#[test]
fn an_index_page_before_the_data_is_refused_by_name() {
    let index = page(1, 3, &[]);
    let pages = [index.clone(), page(0, 3, &7_i32.to_le_bytes())].concat();
    let data = 4 + i64::try_from(index.len()).unwrap_or(0);
    let metadata = Structure(vec![
        (1, I32(1)),
        (4, I32(0)),
        (5, I64(1)),
        (7, I64(i64::try_from(pages.len()).unwrap_or(i64::MAX))),
        (9, I64(data)),
        (10, I64(4)),
    ]);
    let chunk = Structure(vec![(3, metadata)]);
    let rows = Structure(vec![(1, List(vec![chunk])), (3, I64(1))]);
    let bytes = file(1, vec![leaf(1, REQUIRED, "a", &[])], &pages, 1, vec![rows]);
    assert!(matches!(
        first(&bytes),
        Err(ParquetError::UnsupportedPage { offset: 4, kind: 1 })
    ));
}

#[test]
fn a_level_encoding_is_ignored_where_a_column_has_no_levels_of_that_kind() {
    // parquet-mr names `BIT_PACKED` for the levels that a required column does not store.
    let bit_packed = page(0, 4, &7_i32.to_le_bytes());
    assert_eq!(
        first(&page_file(1, REQUIRED, &[], &bit_packed, 1, &[])),
        Ok("7".to_owned())
    );
    // A nullable column stores its definition levels, so those must be RLE.
    let stored = page(0, 4, &[2, 0, 0, 0, 2, 1, 7, 0, 0, 0]);
    assert!(matches!(
        first(&page_file(1, OPTIONAL, &[], &stored, 1, &[])),
        Err(ParquetError::UnsupportedEncoding {
            column: 0,
            encoding: 4
        })
    ));
}
