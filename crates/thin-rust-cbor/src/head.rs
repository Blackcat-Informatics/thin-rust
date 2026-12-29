// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The shortest head of an item: its major type and its argument.

pub(crate) const UNSIGNED: u8 = 0;
pub(crate) const NEGATIVE: u8 = 1;
pub(crate) const BYTES: u8 = 2;
pub(crate) const TEXT: u8 = 3;
pub(crate) const ARRAY: u8 = 4;
pub(crate) const MAP: u8 = 5;
pub(crate) const TAG: u8 = 6;
pub(crate) const SIMPLE: u8 = 7;

/// The byte that ends an item of indefinite length.
pub(crate) const BREAK: u8 = 0xff;

/// The number of bytes of the shortest head with this argument.
pub(crate) const fn shortest_len(argument: u64) -> usize {
    match argument {
        0..=23 => 1,
        24..=0xff => 2,
        0x100..=0xffff => 3,
        0x1_0000..=0xffff_ffff => 5,
        _ => 9,
    }
}

/// An encoded head, or a float, which has the form of one.
pub(crate) struct Head {
    bytes: [u8; 9],
    len: usize,
}

impl Head {
    #[inline]
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the argument is below 24 in the branch that narrows it"
    )]
    pub(crate) fn shortest(major: u8, argument: u64) -> Self {
        let major = major << 5;
        if argument < 24 {
            return Self {
                bytes: [major | argument as u8, 0, 0, 0, 0, 0, 0, 0, 0],
                len: 1,
            };
        }
        let (info, width) = match argument {
            0..=0xff => (24, 1),
            0x100..=0xffff => (25, 2),
            0x1_0000..=0xffff_ffff => (26, 4),
            _ => (27, 8),
        };
        let mut bytes = [0; 9];
        bytes[0] = major | info;
        bytes[1..=width].copy_from_slice(&argument.to_be_bytes()[8 - width..]);
        Self {
            bytes,
            len: 1 + width,
        }
    }

    /// A first byte and an argument of at most eight bytes.
    #[inline]
    pub(crate) fn fixed(first: u8, argument: &[u8]) -> Self {
        let len = 1 + argument.len();
        let mut bytes = [first; 9];
        bytes[1..len].copy_from_slice(argument);
        Self { bytes, len }
    }

    pub(crate) fn as_bytes(&self) -> &[u8] {
        &self.bytes[..self.len]
    }
}
