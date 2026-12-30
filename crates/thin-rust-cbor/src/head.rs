// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The encoding of one event: a head and, for a string, its content.

use crate::{Event, Width};

/// Bytes that follow the initial byte in the shortest head for an argument.
/// The lookup takes no branch, since the sizes of real arguments are mixed.
#[inline]
const fn follow(argument: u64) -> u8 {
    /// By the number of significant bytes.
    const FOLLOW: [u8; 9] = [0, 1, 2, 4, 4, 8, 8, 8, 8];
    let bytes = (71 - argument.leading_zeros()) / 8;
    if argument < 24 {
        0
    } else {
        FOLLOW[bytes as usize]
    }
}

/// Bytes of the shortest head that holds an argument.
#[inline]
pub(crate) const fn size(argument: u64) -> u64 {
    1 + follow(argument) as u64
}

/// An initial byte with the argument that follows it.
///
/// Two registers hold it, so it passes between functions without memory.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Head {
    initial: u8,
    argument: u64,
}

impl Head {
    /// The shortest head.
    #[inline]
    pub(crate) const fn new(major: u8, argument: u64) -> Self {
        Self::following(major, argument, follow(argument))
    }

    /// One byte that is a head by itself.
    #[inline]
    pub(crate) const fn byte(byte: u8) -> Self {
        Self {
            initial: byte,
            argument: 0,
        }
    }

    /// A head whose argument takes 0, 1, 2, 4 or 8 following bytes and fits.
    #[inline]
    const fn following(major: u8, argument: u64, follow: u8) -> Self {
        let info = if follow == 0 {
            argument.to_be_bytes()[7]
        } else {
            24 + follow.trailing_zeros().to_be_bytes()[3]
        };
        Self {
            initial: major << 5 | info,
            argument,
        }
    }

    /// The head in the stated width, or none where the argument does not fit.
    fn sized(major: u8, argument: u64, width: Width) -> Option<Self> {
        let (follow, largest) = match width {
            Width::Preferred => return Some(Self::new(major, argument)),
            Width::Immediate => (0, 23),
            Width::One => (1, 0xff),
            Width::Two => (2, 0xffff),
            Width::Four => (4, 0xffff_ffff),
            Width::Eight => (8, u64::MAX),
        };
        (argument <= largest).then(|| Self::following(major, argument, follow))
    }

    /// Bytes that follow the initial byte.
    #[inline]
    const fn follow(self) -> usize {
        match self.initial & 31 {
            info @ 24..=27 => 1 << (info - 24),
            _ => 0,
        }
    }

    #[inline]
    pub(crate) const fn len(self) -> usize {
        1 + self.follow()
    }

    /// The first eight bytes of the head, with bytes without meaning after its
    /// end, and the ninth.
    #[inline]
    pub(crate) const fn bytes(self) -> ([u8; 8], u8) {
        // The argument moves to the most significant end.
        let argument = self.argument << ((64 - 8 * self.follow()) & 63);
        let first = (self.initial as u64) << 56 | argument >> 8;
        (first.to_be_bytes(), argument.to_be_bytes()[7])
    }
}

/// The preferred encoding of an event. `End` gives the break byte, and a simple
/// value that has an event of its own gives none.
#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "a call returns the head through memory, and reading it back stalls the processor"
)]
pub(crate) fn preferred<'a>(event: &Event<'a>) -> Option<(Head, &'a [u8])> {
    let head = match *event {
        Event::Unsigned(n) => Head::new(0, n),
        Event::Negative(n) => Head::new(1, n),
        Event::Bytes(content) => return Some((Head::new(2, content.len() as u64), content)),
        Event::Text(content) => {
            return Some((Head::new(3, content.len() as u64), content.as_bytes()));
        }
        Event::BeginArray(Some(n)) => Head::new(4, n),
        Event::BeginMap(Some(n)) => Head::new(5, n),
        Event::Tag(n) => Head::new(6, n),
        Event::Bool(value) => Head::byte(0xf4 + u8::from(value)),
        Event::Null => Head::byte(0xf6),
        Event::Undefined => Head::byte(0xf7),
        Event::Simple(value @ 0..=19) => Head::byte(0xe0 | value),
        Event::Simple(value @ 32..) => Head::following(7, u64::from(value), 1),
        Event::Simple(_) => return None,
        Event::Float(value) => {
            if let Some(half) = value.half() {
                Head::following(7, half, 2)
            } else if let Some(single) = value.single() {
                Head::following(7, single, 4)
            } else {
                Head::following(7, value.to_bits(), 8)
            }
        }
        Event::BeginBytes => Head::byte(0x5f),
        Event::BeginText => Head::byte(0x7f),
        Event::BeginArray(None) => Head::byte(0x9f),
        Event::BeginMap(None) => Head::byte(0xbf),
        Event::End => Head::byte(0xff),
    };
    Some((head, &[]))
}

/// The encoding of an event in a stated width, or none where the event does
/// not admit that width or has no preferred encoding.
pub(crate) fn encode<'a>(event: &Event<'a>, width: Width) -> Option<(Head, &'a [u8])> {
    let (preferred, content) = preferred(event)?;
    let head = match (*event, width) {
        (_, Width::Preferred)
        | (Event::Simple(32..), Width::One)
        | (
            Event::Simple(0..=19) | Event::Bool(_) | Event::Null | Event::Undefined,
            Width::Immediate,
        ) => preferred,
        (Event::Float(value), Width::Two) => Head::following(7, value.half()?, 2),
        (Event::Float(value), Width::Four) => Head::following(7, value.single()?, 4),
        (Event::Float(value), Width::Eight) => Head::following(7, value.to_bits(), 8),
        (Event::Unsigned(n), _) => Head::sized(0, n, width)?,
        (Event::Negative(n), _) => Head::sized(1, n, width)?,
        (Event::Bytes(_), _) => Head::sized(2, content.len() as u64, width)?,
        (Event::Text(_), _) => Head::sized(3, content.len() as u64, width)?,
        (Event::BeginArray(Some(n)), _) => Head::sized(4, n, width)?,
        (Event::BeginMap(Some(n)), _) => Head::sized(5, n, width)?,
        (Event::Tag(n), _) => Head::sized(6, n, width)?,
        _ => return None,
    };
    Some((head, content))
}

/// Bytes that the event takes in its preferred width.
#[inline]
pub(crate) fn shortest(event: &Event<'_>) -> u64 {
    let string = |len: usize| size(len as u64) + len as u64;
    match *event {
        Event::Unsigned(n)
        | Event::Negative(n)
        | Event::Tag(n)
        | Event::BeginArray(Some(n))
        | Event::BeginMap(Some(n)) => size(n),
        Event::Bytes(content) => string(content.len()),
        Event::Text(content) => string(content.len()),
        Event::Simple(value) => size(u64::from(value)),
        Event::Float(value) if value.half().is_some() => 3,
        Event::Float(value) if value.single().is_some() => 5,
        Event::Float(_) => 9,
        _ => 1,
    }
}
