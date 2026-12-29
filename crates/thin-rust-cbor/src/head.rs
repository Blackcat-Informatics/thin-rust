// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The shortest head of an item: its major type and its argument.

use alloc::vec::Vec;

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

/// A head: its first byte and an argument of `width` bytes, which are pushed as
/// constant-size writes. A float has the form of a head, with its bits as the
/// argument.
#[derive(Clone, Copy)]
pub(crate) struct Head {
    first: u8,
    argument: u64,
    width: u8,
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "each narrowing follows the range check that makes it exact"
)]
impl Head {
    /// The shortest head of `argument` under `major`.
    #[inline]
    pub(crate) fn shortest(major: u8, argument: u64) -> Self {
        let first = major << 5;
        if argument < 24 {
            return Self {
                first: first | argument as u8,
                argument: 0,
                width: 0,
            };
        }
        let (info, width) = match argument {
            0..=0xff => (24, 1),
            0x100..=0xffff => (25, 2),
            0x1_0000..=0xffff_ffff => (26, 4),
            _ => (27, 8),
        };
        Self {
            first: first | info,
            argument,
            width,
        }
    }

    /// A first byte, then `width` bytes of `bits`, most significant first.
    #[inline]
    pub(crate) const fn bits(first: u8, bits: u64, width: u8) -> Self {
        Self {
            first,
            argument: bits,
            width,
        }
    }

    /// The number of bytes that [`Self::push`] appends.
    #[inline]
    pub(crate) const fn len(self) -> usize {
        1 + self.width as usize
    }

    /// Append the head to `out`. The widths are constants, so each arm copies a
    /// fixed number of bytes and does not call `memcpy`.
    #[inline]
    pub(crate) fn push(self, out: &mut Vec<u8>) {
        out.push(self.first);
        match self.width {
            0 => {}
            1 => out.push(self.argument as u8),
            2 => out.extend_from_slice(&(self.argument as u16).to_be_bytes()),
            4 => out.extend_from_slice(&(self.argument as u32).to_be_bytes()),
            _ => out.extend_from_slice(&self.argument.to_be_bytes()),
        }
    }
}
