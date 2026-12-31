// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Decide by the schema, total a decimal column, walk lists of text, and observe a
//! refusal by a limit and one of a cut stream.

#![forbid(unsafe_code)]

use thin_rust_arrow_ipc::{ArrowError, DataType, Ending, LimitKind, Limits, StreamReader, Values};

const STREAM: &[u8] = &include!("../tests/fixtures/table.rs");

const LIMITS: Limits = Limits {
    input_bytes: 4096,
    decoded_bytes: 4096,
    memory_bytes: 4096,
    depth: 4,
    fields: 16,
    rows: 100,
    cells: 1000,
    text_bytes: 1000,
    work: 10_000,
};

/// The sum of the prices in hundredths, and the number of tags.
fn totals(stream: &[u8], limits: Limits) -> Result<(i128, usize), ArrowError> {
    let mut reader = StreamReader::new(stream, limits, Ending::Marker)?;
    let has_decimal = reader.schema().fields().any(|field| {
        field.name() == "price" && matches!(field.data_type(), DataType::Decimal { scale: 2, .. })
    });
    assert!(has_decimal);
    let (mut sum, mut tags) = (0, 0);
    while let Some(batch) = reader.next_batch()? {
        for column in batch.columns() {
            let valid = (0..column.len()).filter(|&row| column.is_valid(row));
            match column.values() {
                Values::I128(prices) => {
                    sum += valid.filter_map(|row| prices.get(row)).sum::<i128>();
                }
                Values::Lists(lists) => {
                    tags += valid
                        .filter_map(|row| lists.get(row))
                        .map(|list| (0..list.len()).filter(|&at| list.is_valid(at)).count())
                        .sum::<usize>();
                }
                _ => {}
            }
        }
    }
    Ok((sum, tags))
}

fn main() {
    assert_eq!(totals(STREAM, LIMITS), Ok((1_000_001_248, 3)));

    // The first batch has three rows and the second has one.
    let three = Limits { rows: 3, ..LIMITS };
    assert!(matches!(
        totals(STREAM, three),
        Err(ArrowError::Limit {
            kind: LimitKind::Rows,
            limit: 3,
            ..
        })
    ));

    let end = STREAM.len() - 8;
    assert_eq!(
        totals(&STREAM[..end], LIMITS),
        Err(ArrowError::MissingEnd { offset: end })
    );
}
