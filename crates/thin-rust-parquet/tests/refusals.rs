// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Files that are not read, damaged files and the limits of the caller.

#![forbid(unsafe_code)]

mod common;

use common::WIDE;
use thin_rust_parquet::{LimitKind, Limits, ParquetError, ParquetFile};

const FLAT: &[u8] = &include!("fixtures/flat.rs");
const NESTED: &[u8] = &include!("fixtures/nested.rs");
const NESTED_V2: &[u8] = &include!("fixtures/nested-v2.rs");
const COMPRESSED: &[u8] = &include!("fixtures/compressed.rs");
const DICTIONARY: &[u8] = &include!("fixtures/dictionary.rs");
const DELTA: &[u8] = &include!("fixtures/delta.rs");
const SPLIT: &[u8] = &include!("fixtures/split.rs");
const ENCRYPTED: &[u8] = &include!("fixtures/encrypted.rs");
const ENCRYPTED_PLAIN_FOOTER: &[u8] = &include!("fixtures/encrypted-plain-footer.rs");

/// Reads all that a file holds: its footer, its Arrow schema and every column.
pub(crate) fn read_all(bytes: &[u8], limits: Limits) -> Result<(), ParquetError> {
    let mut file = ParquetFile::open(bytes, limits)?;
    file.arrow_schema()?;
    for group in 0..file.row_groups() {
        for index in 0..file.columns() {
            for event in file.column(group, index)? {
                event?;
            }
        }
    }
    Ok(())
}

#[test]
fn a_compression_a_dictionary_and_another_encoding_are_refused_by_name() {
    let refusal = |bytes| read_all(bytes, WIDE);
    assert!(matches!(
        refusal(COMPRESSED),
        Err(ParquetError::UnsupportedCompression {
            column: 0,
            codec: 1
        })
    ));
    assert!(matches!(
        refusal(DICTIONARY),
        Err(ParquetError::UnsupportedPage { kind: 2, .. })
    ));
    assert!(matches!(
        refusal(DELTA),
        Err(ParquetError::UnsupportedEncoding { encoding: 5, .. })
    ));
    assert!(matches!(
        refusal(SPLIT),
        Err(ParquetError::UnsupportedEncoding { encoding: 9, .. })
    ));
    for bytes in [ENCRYPTED, ENCRYPTED_PLAIN_FOOTER] {
        assert!(matches!(
            refusal(bytes),
            Err(ParquetError::Encrypted { .. })
        ));
    }
}

#[test]
fn a_group_or_column_that_the_file_does_not_have_is_refused() -> Result<(), ParquetError> {
    let mut file = ParquetFile::open(NESTED, WIDE)?;
    for (group, column) in [(1, 0), (0, 6)] {
        assert_eq!(
            file.column(group, column).map(|_| ()),
            Err(ParquetError::NoColumn { group, column })
        );
    }
    Ok(())
}

#[test]
fn every_cut_of_a_file_is_refused() {
    for bytes in [FLAT, NESTED, NESTED_V2] {
        assert_eq!(read_all(bytes, WIDE), Ok(()));
        for length in 0..bytes.len() {
            assert!(read_all(&bytes[..length], WIDE).is_err(), "cut at {length}");
        }
    }
}

/// The start and the end of the footer of a file.
fn footer(bytes: &[u8]) -> (usize, usize) {
    let end = bytes.len() - 8;
    let length = bytes[end..]
        .first_chunk()
        .map_or(0, |length| u32::from_le_bytes(*length));
    (end - length as usize, end)
}

/// A file that ends after `body`, whose last `footer` bytes are its footer.
fn sealed(body: &[u8], footer: usize) -> Vec<u8> {
    let length = u32::try_from(footer).unwrap_or(u32::MAX).to_le_bytes();
    [body, &length, b"PAR1"].concat()
}

#[test]
fn every_cut_of_a_footer_is_refused_where_its_length_agrees() {
    for bytes in [FLAT, NESTED, NESTED_V2] {
        let (start, end) = footer(bytes);
        assert_eq!(sealed(&bytes[..end], end - start), bytes);
        for cut in start..end {
            let refusal = read_all(&sealed(&bytes[..cut], cut - start), WIDE);
            assert!(
                matches!(refusal, Err(ParquetError::MalformedMetadata { .. })),
                "cut at {cut}: {refusal:?}"
            );
        }
    }
}

#[test]
fn every_other_footer_length_is_refused() {
    for bytes in [FLAT, NESTED, NESTED_V2] {
        let (start, end) = footer(bytes);
        for length in (0..end - 4).filter(|&length| length != end - start) {
            let refusal = read_all(&sealed(&bytes[..end], length), WIDE);
            assert!(refusal.is_err(), "length {length}");
        }
        // The footer would start within the first magic number or before the file.
        for length in [end - 3, end, end + 1, u32::MAX as usize] {
            assert_eq!(
                read_all(&sealed(&bytes[..end], length), WIDE),
                Err(ParquetError::Truncated { offset: end })
            );
        }
    }
}

#[test]
fn a_file_has_its_magic_number_at_both_ends_and_a_footer_between() {
    let last = FLAT.len() - 4;
    for offset in [0, last] {
        let mut bytes = FLAT.to_vec();
        bytes[offset] = b'Q';
        assert_eq!(
            read_all(&bytes, WIDE),
            Err(ParquetError::NotParquet { offset })
        );
    }
    assert_eq!(
        read_all(b"PAR1PAR1", WIDE),
        Err(ParquetError::Truncated { offset: 8 })
    );
}

#[test]
fn an_arrow_schema_that_is_not_base64_is_refused() -> Result<(), ParquetError> {
    // The encoded message starts with the bytes ff ff ff ff.
    let at = FLAT.windows(5).position(|bytes| bytes == b"/////");
    let mut bytes = FLAT.to_vec();
    bytes[at.expect("an Arrow schema") + 2] = b'!';
    let mut file = ParquetFile::open(&bytes, WIDE)?;
    assert_eq!(
        file.arrow_schema(),
        Err(ParquetError::InvalidArrowSchema { offset: 2 })
    );
    Ok(())
}

#[test]
fn the_arrow_schema_counts_as_work_each_time_it_is_decoded() -> Result<(), ParquetError> {
    let reads = |work, count| {
        let mut file = ParquetFile::open(FLAT, Limits { work, ..WIDE })?;
        for _ in 0..count {
            file.arrow_schema()?;
        }
        Ok::<_, ParquetError>(())
    };
    let needed = |count| {
        let (mut refused, mut read) = (0, WIDE.work);
        while read - refused > 1 {
            let middle = u64::midpoint(refused, read);
            if reads(middle, count).is_ok() {
                read = middle;
            } else {
                refused = middle;
            }
        }
        read
    };
    // Each byte of the encoded text, which is four for three that are decoded.
    let mut file = ParquetFile::open(FLAT, WIDE)?;
    let decoded = file.arrow_schema()?.map_or(0, |bytes| bytes.len() as u64);
    let text = decoded.div_ceil(3) * 4;
    assert_eq!(needed(1) - needed(0), text);
    assert_eq!(needed(2) - needed(1), text);
    Ok(())
}

/// A changed byte can leave a file that still reads, so what is required is an answer:
/// neither a panic nor a step beyond a limit.
#[test]
fn every_changed_byte_gives_values_or_a_refusal() {
    for bytes in [FLAT, NESTED, NESTED_V2] {
        let mut changed = bytes.to_vec();
        for at in 0..bytes.len() {
            for flip in [0x01, 0x10, 0x80, 0xff] {
                changed[at] = bytes[at] ^ flip;
                let _ = read_all(&changed, WIDE);
            }
            changed[at] = bytes[at];
        }
    }
}

/// The least value of one limit with which the file is read in full.
fn least(bytes: &[u8], limit: impl Fn(u64) -> Limits) -> u64 {
    let (mut refused, mut read) = (0, 1 << 20);
    while read - refused > 1 {
        let middle = u64::midpoint(refused, read);
        if read_all(bytes, limit(middle)).is_ok() {
            read = middle;
        } else {
            refused = middle;
        }
    }
    read
}

/// A limit, the limits that set it to a value, and the least value where it is known.
type Case<'a> = (LimitKind, &'a dyn Fn(u64) -> Limits, Option<u64>);

#[test]
fn each_limit_admits_what_the_file_needs_and_refuses_one_less() {
    let size = |value: u64| usize::try_from(value).expect("a small value");
    let input = |value| Limits {
        input_bytes: size(value),
        ..WIDE
    };
    let decoded = |value| Limits {
        decoded_bytes: value,
        ..WIDE
    };
    let memory = |value| Limits {
        memory_bytes: size(value),
        ..WIDE
    };
    let depth = |value| Limits {
        depth: size(value),
        ..WIDE
    };
    let fields = |value| Limits {
        fields: size(value),
        ..WIDE
    };
    let rows = |value| Limits {
        rows: value,
        ..WIDE
    };
    let cells = |value| Limits {
        cells: value,
        ..WIDE
    };
    let text = |value| Limits {
        text_bytes: value,
        ..WIDE
    };
    let work = |value| Limits {
        work: value,
        ..WIDE
    };
    // The file has 4 rows, 17 elements below the root of its schema, lists of lists of
    // strings, and 31 slots in its 6 columns.
    let cases: [Case<'_>; 9] = [
        (LimitKind::Input, &input, Some(NESTED.len() as u64)),
        (LimitKind::Decoded, &decoded, None),
        (LimitKind::Memory, &memory, None),
        (LimitKind::Depth, &depth, Some(3)),
        (LimitKind::Fields, &fields, Some(17)),
        (LimitKind::Rows, &rows, Some(4)),
        (LimitKind::Cells, &cells, Some(31)),
        (LimitKind::Text, &text, None),
        (LimitKind::Work, &work, None),
    ];
    for (kind, limit, expected) in cases {
        let least = least(NESTED, limit);
        if let Some(expected) = expected {
            assert_eq!(least, expected, "{kind}");
        }
        let refusal = read_all(NESTED, limit(least - 1));
        assert!(
            matches!(refusal, Err(ParquetError::Limit { kind: found, .. }) if found == kind),
            "{kind}: {refusal:?}"
        );
    }
}
