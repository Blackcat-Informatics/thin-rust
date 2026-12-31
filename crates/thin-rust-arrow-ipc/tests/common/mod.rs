// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Limits that no fixture reaches, and arrays as text.

use thin_rust_arrow_ipc::{Array, ArrowError, Ending, Limits, StreamReader, Values};

pub(crate) const WIDE: Limits = Limits {
    input_bytes: 1 << 20,
    decoded_bytes: 1 << 20,
    memory_bytes: 1 << 20,
    depth: 16,
    fields: 256,
    rows: 1 << 16,
    cells: 1 << 16,
    text_bytes: 1 << 16,
    work: 1 << 20,
};

/// Every column of every batch as text, one line for each column.
pub(crate) fn render_stream(
    input: &[u8],
    limits: Limits,
    ending: Ending,
) -> Result<String, ArrowError> {
    let mut reader = StreamReader::new(input, limits, ending)?;
    let mut text = String::new();
    while let Some(batch) = reader.next_batch()? {
        for column in batch.columns() {
            assert_eq!(column.len(), batch.rows());
            text.push_str(column.field().name());
            text.push(' ');
            text.push_str(&render(&column));
            text.push('\n');
        }
    }
    Ok(text)
}

fn render(array: &Array<'_, '_>) -> String {
    let slots: Vec<String> = (0..array.len())
        .map(|index| {
            if array.is_valid(index) {
                slot(&array.values(), index)
            } else {
                "null".to_owned()
            }
        })
        .collect();
    format!("[{}]", slots.join(", "))
}

fn slot(values: &Values<'_, '_>, index: usize) -> String {
    macro_rules! shown {
        ($values:expr) => {{
            // As text, because a changed stream can hold a number that is not equal to itself.
            let text = $values.get(index).map(|value| format!("{value:?}"));
            let next = $values.iter().nth(index).map(|value| format!("{value:?}"));
            assert_eq!(text, next);
            assert!($values.get($values.len()).is_none());
            text
        }};
    }
    let text = match values {
        Values::Bool(values) => shown!(values),
        Values::I8(values) => shown!(values),
        Values::I16(values) => shown!(values),
        Values::I32(values) => shown!(values),
        Values::I64(values) => shown!(values),
        Values::I128(values) => shown!(values),
        Values::U8(values) => shown!(values),
        Values::U16(values) => shown!(values),
        Values::U32(values) => shown!(values),
        Values::U64(values) => shown!(values),
        Values::F16(values) => shown!(values),
        Values::F32(values) => shown!(values),
        Values::F64(values) => shown!(values),
        Values::DayTime(values) => shown!(values),
        Values::MonthDayNano(values) => shown!(values),
        Values::FixedBinary(values) => shown!(values),
        Values::Binary(values) => shown!(values),
        Values::Text(values) => shown!(values),
        Values::Lists(lists) => lists.get(index).map(|list| render(&list)),
        Values::Struct(children) => {
            let members: Vec<String> = children
                .clone()
                .map(|child| {
                    let value = if child.is_valid(index) {
                        slot(&child.values(), index)
                    } else {
                        "null".to_owned()
                    };
                    format!("{}: {value}", child.field().name())
                })
                .collect();
            Some(format!("{{{}}}", members.join(", ")))
        }
        _ => None,
    };
    text.unwrap_or_else(|| unreachable!("a valid slot has a value"))
}
