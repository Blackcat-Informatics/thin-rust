// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Decide by the schema, total a decimal column, walk lists of text, observe a refusal by a
//! limit and one of a cut stream, and write a table that reads again.

#![forbid(unsafe_code)]

use thin_rust_arrow_ipc::{
    ArrowError, DataType, Ending, FieldSpec, LimitKind, Limits, StreamReader, StreamWriter, Values,
    WriteLimits,
};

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

const WRITE_LIMITS: WriteLimits = WriteLimits {
    output_bytes: 4096,
    memory_bytes: 4096,
    depth: 4,
    fields: 16,
    rows: 100,
    cells: 1000,
    text_bytes: 1000,
    work: 10_000,
};

/// Writes prices in hundredths, each with its tags.
fn write(rows: &[(Option<i128>, &[&str])]) -> Result<Vec<u8>, ArrowError> {
    let price = DataType::Decimal {
        bits: 128,
        precision: 9,
        scale: 2,
    };
    let item = [FieldSpec::new("item", DataType::Utf8).required()];
    let fields = [
        FieldSpec::new("price", price),
        FieldSpec::new("tags", DataType::List).with_children(&item),
    ];
    let mut stream = Vec::new();
    let mut writer = StreamWriter::new(&fields, &[], WRITE_LIMITS, &mut stream)?;
    writer.batch(&mut stream, rows.len(), |batch| {
        batch.fixed(rows.iter().map(|row| row.0))?;
        batch.lists(rows.iter().map(|row| Some(row.1.len())))?;
        batch.texts(rows.iter().flat_map(|row| row.1).map(Some))
    })?;
    writer.finish(&mut stream)?;
    Ok(stream)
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

    let written = write(&[(Some(250), &["a", "b"]), (None, &[]), (Some(-1), &["c"])]);
    assert_eq!(
        written.and_then(|stream| totals(&stream, LIMITS)),
        Ok((249, 3))
    );
}
