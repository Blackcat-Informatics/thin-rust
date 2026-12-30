// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Emit Rust for flat, required CDDL records into a caller-owned formatter.
#![forbid(unsafe_code)]
#![no_std]
use core::fmt::Write;
use thin_rust_cddl::{Field, Label, Occurrence, Schema, Type};

/// Why a record could not be generated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// A model name must begin with an ASCII capital and contain only ASCII
    /// letters and digits. The Rust keyword Self is reserved.
    Name,
    /// Unknown root rule.
    Rule,
    /// The schema requires a representation outside the generator subset.
    Unsupported,
    /// The caller's formatter refused output.
    Output,
}
impl From<core::fmt::Error> for Error {
    fn from(_: core::fmt::Error) -> Self {
        Self::Output
    }
}

/// Emit a named Rust model with typed encode and decode derives. Field names
/// use their array position or numeric map label. Text and bytes borrow input.
/// Unsigned ranges use checked constructors. Discard partial output on error.
///
/// # Errors
/// Refuse unsupported shapes, invalid identifiers and destination failures.
pub fn generate(
    schema: &Schema<'_>,
    rule: &str,
    name: &str,
    out: &mut impl Write,
) -> Result<(), Error> {
    if !name.as_bytes().first().is_some_and(u8::is_ascii_uppercase)
        || name == "Self"
        || !name.bytes().all(|b| b.is_ascii_alphanumeric())
    {
        return Err(Error::Name);
    }
    let root = schema.rule(rule).ok_or(Error::Rule)?;
    let (repr, fields) = match schema.get(root) {
        Some(Type::Map(f)) => ("map", f),
        Some(Type::Array(f)) => ("array", f),
        _ => return Err(Error::Unsupported),
    };
    if fields.is_empty() {
        return Err(Error::Unsupported);
    }
    let lifetime = if fields
        .iter()
        .any(|f| matches!(schema.get(f.value), Some(Type::Text(_) | Type::Bytes(_))))
    {
        "<'a>"
    } else {
        ""
    };
    writeln!(
        out,
        "/// A typed CBOR record.\n#[derive(Debug, PartialEq, Eq, thin_rust_cbor_derive::Encode, thin_rust_cbor_derive::Decode)]"
    )?;
    writeln!(out, "#[cbor({repr})]\npub struct {name}{lifetime} {{")?;
    for (index, field) in fields.iter().enumerate() {
        emit(schema, field, index, out)?;
    }
    writeln!(out, "}}")?;
    Ok(())
}

fn emit(
    schema: &Schema<'_>,
    field: &Field<'_>,
    index: usize,
    out: &mut impl Write,
) -> Result<(), Error> {
    if field.occurrence != Occurrence::One {
        return Err(Error::Unsupported);
    }
    match field.label {
        Some(Label::Number(n)) => write!(
            out,
            "    /// Value at map label {n}.\n    #[cbor({n})]\n    pub field_{n}: "
        )?,
        None => write!(
            out,
            "    /// Value at array position {index}.\n    pub field_{index}: "
        )?,
        Some(Label::Text(_)) => return Err(Error::Unsupported),
    }
    match schema.get(field.value) {
        Some(Type::Integer(0, high)) if *high == i128::from(u64::MAX) => writeln!(out, "u64,")?,
        Some(Type::Integer(lo, hi)) if *lo >= 0 => {
            writeln!(out, "thin_rust_cbor_typed::Bounded<{lo}, {hi}>,")?;
        }
        Some(Type::Text(None)) => writeln!(out, "&'a str,")?,
        Some(Type::Bytes(None)) => writeln!(out, "&'a [u8],")?,
        Some(Type::Bool(None)) => writeln!(out, "bool,")?,
        Some(Type::Float) => writeln!(out, "thin_rust_cbor_typed::Float,")?,
        Some(Type::Null) => writeln!(out, "(),")?,
        _ => return Err(Error::Unsupported),
    }
    Ok(())
}
