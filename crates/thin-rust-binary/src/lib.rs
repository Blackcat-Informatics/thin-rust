// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Execute bounded field reads over one logical sequence of bytes.

#![forbid(unsafe_code)]
#![no_std]

mod read;

use read::Reader;

/// A declaration index and its zero-based repetition in that declaration.
/// Skipped declarations retain their indexes and have no occurrences.
#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
pub struct Id {
    /// Position in the field list.
    pub field: usize,
    /// Position within this field's repetitions.
    pub index: u64,
}

/// A fixed quantity or a decoded integer from an earlier field.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Operand {
    /// A value from the declaration.
    Literal(u64),
    /// A particular earlier integer.
    Earlier(Id),
}

/// Direction from the declared origin to a reference target.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Direction {
    /// Add the unsigned distance.
    Forward,
    /// Subtract the unsigned distance.
    Backward,
}

/// The location of a field's first occurrence.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Position {
    /// An absolute bit offset from the start of the input.
    Bit(u64),
    /// An earlier unsigned integer specifies a byte displacement.
    Relative {
        /// Absolute byte origin, including the end of input.
        origin_bytes: u64,
        /// Occurrence containing the distance in bytes.
        distance: Id,
        /// Whether the target precedes or follows the origin.
        direction: Direction,
        /// Required divisor of the target byte offset. Use one for any byte.
        alignment: u64,
    },
}

/// Order of both bits in an octet and octets in a field.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Order {
    /// Bit zero is the low bit. The first bit read is least significant.
    Little,
    /// Bit zero is the high bit. The first bit read is most significant.
    Big,
}

/// The physical operation for one occurrence.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind<'a> {
    /// Decode an unsigned field of one through 64 bits.
    Unsigned {
        /// Number of stored bits, including leading zeroes.
        bits: u8,
        /// How to number and combine the bits.
        order: Order,
    },
    /// Require this nonempty byte sequence at a byte boundary.
    Exact(&'a [u8]),
    /// Check placement of a nonempty region without interpreting its bits.
    Region(u64),
}

/// Admit a field if the masked integer equals the expected value.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Guard {
    /// Integer in an earlier declaration.
    pub source: Id,
    /// Bits retained for comparison.
    pub mask: u64,
    /// Expected masked value.
    pub expected: u64,
}

/// A run of adjacent, equal-width occurrences. Read in declaration order.
/// A false guard skips the entire field without resolving its count or position.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Field<'a> {
    /// Start of the run.
    pub at: Position,
    /// Operation to apply to each occurrence.
    pub kind: Kind<'a>,
    /// Number of occurrences. A zero count requires no position.
    pub count: Operand,
    /// A missing guard means unconditional presence.
    pub guard: Option<Guard>,
}

impl<'a> Field<'a> {
    /// Declare one unconditional occurrence at an absolute bit offset.
    #[must_use]
    pub const fn once(bit: u64, kind: Kind<'a>) -> Self {
        Self {
            at: Position::Bit(bit),
            kind,
            count: Operand::Literal(1),
            guard: None,
        }
    }
}

/// Result of interpreting a single span.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Value {
    /// An unsigned integer. Its original width remains in the event.
    Unsigned(u64),
    /// A verified byte sequence.
    Exact,
    /// An uninterpreted region.
    #[default]
    Region,
}

/// A physical occurrence. The declaration and input determine its identity.
/// The span is half-open, measured in the declared bit order.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Event {
    /// Declaration and repetition that produced this event.
    pub id: Id,
    /// Absolute bit offset in the logical concatenation.
    pub start_bit: u64,
    /// Original extent, independent of the decoded value.
    pub width_bits: u64,
    /// The observed value or kind of verified span.
    pub value: Value,
}

/// Why a read stopped. Offsets refer to the concatenation of input chunks.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Error {
    /// The caller requested a stop.
    Cancelled,
    /// Another unit would exceed the caller's work allowance.
    Work,
    /// The output lacks room for this field's run.
    Capacity(usize),
    /// A dependency has no earlier occurrence.
    Missing(Id),
    /// An operand names a noninteger.
    NotInteger(Id),
    /// Arithmetic exceeded the coordinate range, including subtraction below zero.
    Overflow,
    /// An origin exceeds the input length, or a run ends beyond it.
    Truncated {
        /// Required end in bits.
        end_bit: u64,
        /// Available length in bits.
        available_bits: u64,
    },
    /// This declaration has a zero width or an integer wider than 64 bits.
    Width(usize),
    /// This declaration specifies zero alignment or an unaligned position.
    Alignment(usize),
    /// Absolute offset of the first differing byte of an exact match.
    Mismatch(u64),
}

/// Read fields in declaration order, returning only the populated output.
///
/// Pass `&[bytes]` for a single slice. Chunks may be empty. The caller's
/// output is the entire variable storage budget. The reader allocates nothing.
/// Locations and extents use unsigned 64-bit bit counts. Explicitly overlapping
/// fields are allowed. The caller decides whether they are meaningful.
///
/// Each chunk in the initial length pass, declaration, occurrence, byte
/// examined and chunk boundary traversed costs one work unit. Each lookup
/// costs the bit length of the number of prior events, plus one. The stop
/// callback is checked at each charge, including a lookup charged as a unit.
///
/// # Errors
///
/// Returns the first [`Error`] in execution order. Discard the entire
/// output on error, including any earlier writes. A skipped or empty run emits
/// no event. A missing operand differs from an earlier integer with value zero.
///
/// # Panics
///
/// Propagates a panic from the stop callback.
pub fn execute<'out>(
    chunks: &[&[u8]],
    fields: &[Field<'_>],
    output: &'out mut [Event],
    work: u64,
    cancelled: impl FnMut() -> bool,
) -> Result<&'out [Event], Error> {
    let mut reader = Reader::new(chunks, work, cancelled)?;
    let mut filled = 0;
    for (index, field) in fields.iter().enumerate() {
        let (prior, room) = output.split_at_mut(filled);
        filled += reader.run(index, field, prior, room)?;
    }
    Ok(&output[..filled])
}
