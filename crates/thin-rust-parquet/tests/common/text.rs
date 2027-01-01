// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! A file as text.

use std::fmt::Write as _;

use thin_rust_parquet::{DataType, Event, Field, Logical, ParquetError, ParquetFile};

/// The parts of a column: `[` and `]` around a list, and `_` with its depth for a null.
pub(crate) fn column(
    file: &mut ParquetFile<'_>,
    group: usize,
    column: usize,
) -> Result<String, ParquetError> {
    let mut parts = Vec::new();
    for event in file.column(group, column)? {
        parts.push(match event? {
            Event::Open => "[".to_owned(),
            Event::Close => "]".to_owned(),
            Event::Null { depth } => format!("_{depth}"),
            Event::Boolean(value) => value.to_string(),
            Event::Int32(value) => value.to_string(),
            Event::Int64(value) => value.to_string(),
            Event::Int96(value) => hex(&value),
            Event::Float(value) => value.to_string(),
            Event::Double(value) => value.to_string(),
            Event::Bytes(value) => hex(value),
            Event::Text(value) => format!("'{value}'"),
        });
    }
    Ok(parts.join(" "))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold("x".to_owned(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

/// The type of a field, with `?` where it is nullable.
pub(crate) fn describe(field: &Field<'_>) -> String {
    let kind = match field.data_type() {
        DataType::Primitive {
            physical, logical, ..
        } => match logical {
            None => format!("{physical:?}"),
            Some(Logical::Decimal { precision, scale }) => {
                format!("{physical:?}:decimal({precision},{scale})")
            }
            Some(logical) => format!("{physical:?}:{logical:?}"),
        },
        DataType::List(item) => format!("list<{}>", describe(&item)),
        DataType::Map { key, value } => format!(
            "map<{},{}>",
            describe(&key),
            value.map_or_else(String::new, |value| describe(&value))
        ),
        DataType::Struct(fields) => {
            let fields: Vec<_> = fields
                .map(|child| format!("{}:{}", child.name(), describe(&child)))
                .collect();
            format!("struct<{}>", fields.join(","))
        }
    };
    format!("{kind}{}", if field.nullable() { "?" } else { "" })
}

/// The fields of the schema, each with its name and type.
pub(crate) fn schema(file: &ParquetFile<'_>) -> Vec<String> {
    file.schema()
        .map(|field| format!("{} {}", field.name(), describe(&field)))
        .collect()
}
