// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! What the reader refuses, and that no input makes it panic.

#![forbid(unsafe_code)]

mod common;

use common::{WIDE, render_stream};
use thin_rust_arrow_ipc::{
    ArrayFault, ArrowError, DataType, Ending, LimitKind, Limits, StreamReader, read_schema,
};

const TABLE: &[u8] = &include!("fixtures/table.rs");
const EMPTY: &[u8] = &include!("fixtures/empty.rs");
const TYPES: &[u8] = &include!("fixtures/types.rs");
const DICTIONARY: &[u8] = &include!("fixtures/dictionary.rs");
const COMPRESSED: &[u8] = &include!("fixtures/compressed.rs");
const VIEW: &[u8] = &include!("fixtures/view.rs");
const UNION: &[u8] = &include!("fixtures/union.rs");
const RUN_END: &[u8] = &include!("fixtures/run-end.rs");
const FILE: &[u8] = &include!("fixtures/file.rs");
const LEGACY: &[u8] = &include!("fixtures/legacy.rs");
const SPLIT_TEXT: &[u8] = &include!("fixtures/split-text.rs");

fn read(input: &[u8], limits: Limits) -> Result<String, ArrowError> {
    render_stream(input, limits, Ending::Marker)
}

/// The position of the only occurrence of `part`.
fn find(input: &[u8], part: &[u8]) -> usize {
    let mut found = (0..input.len()).filter(|&at| input[at..].starts_with(part));
    match (found.next(), found.next()) {
        (Some(at), None) => at,
        _ => unreachable!("the fixture has the part once"),
    }
}

fn changed(input: &[u8], at: usize, bytes: &[u8]) -> Vec<u8> {
    let mut input = input.to_vec();
    input[at..at + bytes.len()].copy_from_slice(bytes);
    input
}

#[test]
fn a_layout_that_is_not_decoded_has_a_schema_and_no_batch() -> Result<(), ArrowError> {
    let unsupported = ArrowError::UnsupportedType { field: 0 };
    let dictionary = ArrowError::UnsupportedDictionary { field: 0 };
    for (input, data_type, refusal) in [
        (VIEW, DataType::Utf8View, unsupported),
        (RUN_END, DataType::RunEndEncoded, unsupported),
        (DICTIONARY, DataType::Utf8, dictionary),
    ] {
        let mut reader = StreamReader::new(input, WIDE, Ending::Marker)?;
        let field = reader.schema().fields().next();
        assert_eq!(field.map(|field| field.data_type()), Some(data_type));
        assert_eq!(reader.next_batch().err(), Some(refusal));
        // The refusal stays.
        assert_eq!(reader.next_batch().err(), Some(refusal));
    }
    let reader = StreamReader::new(UNION, WIDE, Ending::Marker)?;
    let union = reader
        .schema()
        .fields()
        .next()
        .map(|field| field.data_type());
    let Some(DataType::Union {
        dense: false,
        type_ids: Some(ids),
    }) = union
    else {
        unreachable!("the fixture is a sparse union with type numbers")
    };
    assert!(ids.iter().eq([0, 1]));
    assert_eq!(read(UNION, WIDE), Err(unsupported));

    let reader = StreamReader::new(DICTIONARY, WIDE, Ending::Marker)?;
    let encoding = reader.schema().fields().next().and_then(|f| f.dictionary());
    let Some(encoding) = encoding else {
        unreachable!("the fixture has a dictionary")
    };
    assert_eq!((encoding.id(), encoding.index_bits()), (0, 32));
    assert!(encoding.index_signed() && !encoding.is_ordered());
    Ok(())
}

#[test]
fn compression_and_other_framings_are_refused_by_name() {
    assert!(matches!(
        read(COMPRESSED, WIDE),
        Err(ArrowError::UnsupportedCompression { codec: 1, .. })
    ));
    assert_eq!(read(FILE, WIDE), Err(ArrowError::FileFormat));
    assert_eq!(
        read(LEGACY, WIDE),
        Err(ArrowError::MissingContinuation { offset: 0 })
    );
}

#[test]
fn a_cut_at_every_byte_is_refused_when_the_marker_is_required() {
    for input in [TABLE, TYPES] {
        for end in 0..input.len() {
            assert!(read(&input[..end], WIDE).is_err(), "cut at {end}");
        }
    }
    let end = TABLE.len() - 8;
    assert_eq!(
        read(&TABLE[..end], WIDE),
        Err(ArrowError::MissingEnd { offset: end })
    );
    // The caller can allow the end of the input in place of the marker.
    let ending = Ending::MarkerOrInputEnd;
    assert_eq!(
        render_stream(&TABLE[..end], WIDE, ending),
        read(TABLE, WIDE)
    );
    assert!(render_stream(&TABLE[..end - 1], WIDE, ending).is_err());
}

#[test]
fn bytes_after_the_end_are_refused() {
    let mut longer = TABLE.to_vec();
    longer.push(0);
    let refusal = ArrowError::Trailing {
        offset: TABLE.len(),
    };
    assert_eq!(read(&longer, WIDE), Err(refusal));
    // A batch follows the schema of the table, so the table is not a lone schema.
    assert!(matches!(
        read_schema(TABLE, WIDE),
        Err(ArrowError::Trailing { .. })
    ));
    assert!(read_schema(EMPTY, WIDE).is_ok());
}

#[test]
fn no_changed_byte_makes_the_reader_panic() {
    // The read of a changed stream can succeed, since many bytes are values or padding.
    let limits = Limits {
        memory_bytes: 1 << 14,
        ..WIDE
    };
    for input in [TABLE, TYPES] {
        let mut bytes = input.to_vec();
        for at in 0..bytes.len() {
            let original = bytes[at];
            for value in [0, 0x7f, 0xff, original ^ 1, original.wrapping_add(8)] {
                bytes[at] = value;
                let _ = read(&bytes, limits);
            }
            bytes[at] = original;
        }
    }
}

type SetLimit = fn(&mut Limits, usize);

/// Sets one limit to the least value that admits the table, and to one less.
fn boundary(kind: LimitKind, least: usize, set: SetLimit) {
    let mut limits = WIDE;
    set(&mut limits, least);
    assert!(read(TABLE, limits).is_ok(), "{kind} at {least}");
    set(&mut limits, least - 1);
    let refused = read(TABLE, limits);
    let Err(ArrowError::Limit {
        kind: found, limit, ..
    }) = refused
    else {
        unreachable!("{kind} one below {least} gives {refused:?}")
    };
    assert_eq!((found, limit), (kind, least as u64 - 1));
}

#[test]
fn every_limit_refuses_the_first_step_beyond_it() {
    boundary(LimitKind::Input, TABLE.len(), |limits, value| {
        limits.input_bytes = value;
    });
    boundary(LimitKind::Depth, 2, |limits, value| limits.depth = value);
    boundary(LimitKind::Fields, 8, |limits, value| limits.fields = value);
    boundary(LimitKind::Rows, 4, |limits, value| {
        limits.rows = value as u64;
    });
    // 23 slots in the first batch and 9 in the second.
    boundary(LimitKind::Cells, 32, |limits, value| {
        limits.cells = value as u64;
    });
    // 27 bytes of names, 26 of metadata and 14 of values.
    boundary(LimitKind::Text, 67, |limits, value| {
        limits.text_bytes = value as u64;
    });
    // The least values of the others follow from the layout, so they are searched for.
    let searched: [(LimitKind, SetLimit); 3] = [
        (LimitKind::Decoded, |limits, value| {
            limits.decoded_bytes = value as u64;
        }),
        (LimitKind::Memory, |limits, value| {
            limits.memory_bytes = value;
        }),
        (LimitKind::Work, |limits, value| limits.work = value as u64),
    ];
    for (kind, set) in searched {
        let least = (1..WIDE.memory_bytes).find(|&value| {
            let mut limits = WIDE;
            set(&mut limits, value);
            read(TABLE, limits).is_ok()
        });
        boundary(kind, least.unwrap_or_default(), set);
    }
}

#[test]
fn a_declared_length_beyond_the_input_is_refused_before_it_is_used() {
    // The size of the metadata of the first message.
    let input = changed(EMPTY, 4, &0x7fff_fff8_i32.to_le_bytes());
    assert_eq!(read(&input, WIDE), Err(ArrowError::Truncated { offset: 8 }));
    let input = changed(EMPTY, 4, &(-8_i32).to_le_bytes());
    assert_eq!(
        read(&input, WIDE),
        Err(ArrowError::MalformedMetadata { offset: 4 })
    );
    let input = changed(EMPTY, 4, &12_i32.to_le_bytes());
    assert_eq!(
        read(&input, WIDE),
        Err(ArrowError::Misaligned { offset: 0 })
    );
}

#[test]
fn text_that_is_not_utf8_is_refused_at_its_value() {
    let at = find(TABLE, b"alpha");
    assert_eq!(
        read(&changed(TABLE, at + 1, &[0xff]), WIDE),
        Err(ArrowError::InvalidText { offset: at })
    );
    // The two values are UTF-8 together, and neither is alone.
    let at = find(SPLIT_TEXT, "é".as_bytes());
    assert_eq!(
        read(SPLIT_TEXT, WIDE),
        Err(ArrowError::InvalidText { offset: at })
    );
}

#[test]
fn offsets_and_null_counts_must_agree_with_the_data() {
    let refused = |input: &[u8]| match read(input, WIDE) {
        Err(ArrowError::InvalidArray { field, fault, .. }) => Some((field, fault)),
        _ => None,
    };
    // The offsets of the names in the first batch.
    let offsets: Vec<u8> = [0_i32, 5, 5, 10].map(i32::to_le_bytes).concat();
    let at = find(TABLE, &offsets);
    for (index, value) in [(0, -1_i32), (1, 6), (3, 4), (3, 1000)] {
        let input = changed(TABLE, at + index * 4, &value.to_le_bytes());
        assert_eq!(refused(&input), Some((1, ArrayFault::Offsets)), "{value}");
    }
    // The first array description is that of `id`, with three slots and no null.
    let node: Vec<u8> = [3_i64, 0, 3, 1, 3, 1, 3, 1].map(i64::to_le_bytes).concat();
    let at = find(TABLE, &node);
    for (index, value, fault) in [
        (0, 2_i64, ArrayFault::Length),
        (0, -1, ArrayFault::Length),
        (1, 1, ArrayFault::NullCount),
        (1, -1, ArrayFault::NullCount),
    ] {
        let input = changed(TABLE, at + index * 8, &value.to_le_bytes());
        assert_eq!(refused(&input), Some((0, fault)), "{value}");
    }
}

/// Kind 27 is not a type of the format. The refusal names the field and the kind. Byte 171
/// of the fixture is the kind of field 31.
#[test]
fn a_type_number_that_the_format_does_not_define_is_refused() {
    let input = changed(TYPES, 171, &[27]);
    assert_eq!(
        read(&input, WIDE),
        Err(ArrowError::UnknownType {
            field: 31,
            kind: 27
        })
    );
}

/// The null column of `types.rs` has three slots, all null. Its node is the first of the
/// batch, at byte 2888, and its null count is the second number of that node. A null count
/// below the length is refused, since every slot of a null array is null.
#[test]
fn a_null_array_with_a_count_of_valid_slots_is_refused() {
    let input = changed(TYPES, 2888 + 8, &[2]);
    assert_eq!(
        read(&input, WIDE),
        Err(ArrowError::InvalidArray {
            field: 0,
            fault: ArrayFault::NullCount,
            offset: 2888,
        })
    );
}

/// Byte 30 of `types.rs` is the metadata version of the schema message. Version 0 is not
/// one that the reader takes.
#[test]
fn a_metadata_version_other_than_4_or_5_is_refused() {
    let input = changed(TYPES, 30, &[0, 0]);
    assert_eq!(
        read(&input, WIDE),
        Err(ArrowError::UnsupportedVersion {
            offset: 0,
            version: 0,
        })
    );
}

/// Bytes 1636 to 1639 of `types.rs` hold the bit width of the integer field `i8`. The
/// width 12 is not one that the format defines, so the field's type is invalid.
#[test]
fn an_integer_width_that_the_format_does_not_define_is_refused() {
    let input = changed(TYPES, 1636, &12_i32.to_le_bytes());
    assert_eq!(
        read(&input, WIDE),
        Err(ArrowError::InvalidType { field: 1 })
    );
}

/// Bytes 2884 to 2887 of `types.rs` hold the number of nodes of its first batch. One node
/// fewer than the fields is refused, and nothing is read from the nodes beyond the count.
#[test]
fn a_batch_with_too_few_nodes_is_refused() {
    let input = changed(TYPES, 2884, &33_u32.to_le_bytes());
    assert_eq!(
        read(&input, WIDE),
        Err(ArrowError::ArrayCount {
            offset: 2888,
            expected: 34,
            found: 33,
        })
    );
}

/// Bytes 1788 to 1791 of `types.rs` hold the number of buffers of its first batch. One
/// buffer fewer than the types require is refused.
#[test]
fn a_batch_with_too_few_buffers_is_refused() {
    let input = changed(TYPES, 1788, &67_u32.to_le_bytes());
    assert!(
        matches!(
            read(&input, WIDE),
            Err(ArrowError::BufferCount {
                offset: 1792,
                found: 67,
                ..
            })
        ),
        "{:?}",
        read(&input, WIDE)
    );
}
