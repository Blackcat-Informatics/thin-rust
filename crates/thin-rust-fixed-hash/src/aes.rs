// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! One AES encryption round (FIPS 197), and its form without processor
//! instructions.
//!
//! The round is `SubBytes`, `ShiftRows`, `MixColumns` and the exclusive or with the
//! round key, in this order. Byte `i` of a block stands in row `i mod 4` and
//! column `i div 4` of the state array, as FIPS 197 fills it from an input.
//!
//! [`Table`] looks bytes up in memory, so its time can depend on them. The keys
//! of this crate are constants that anyone can read, and the hash protects no
//! secret. The round is therefore unfit for a cipher.

/// A form of the AES round, with the block it works on.
///
/// A value of the type is the evidence that this processor can run the form.
pub(crate) trait Aes: Copy {
    /// Sixteen bytes in the form that the round takes.
    type Block: Copy;

    /// The block with `low` in bytes 0 to 7 and `high` in bytes 8 to 15, each
    /// little-endian.
    fn block(self, low: u64, high: u64) -> Self::Block;

    /// The two words of a block, as [`block`](Self::block) takes them.
    fn words(self, block: Self::Block) -> (u64, u64);

    /// The exclusive or of two blocks.
    fn xor(self, a: Self::Block, b: Self::Block) -> Self::Block;

    /// One round. The key is added last.
    fn round(self, state: Self::Block, key: Self::Block) -> Self::Block;

    /// Does the work in a function that is compiled for this form.
    fn run<W: Work>(self, work: W) -> W::Output;
}

/// A piece of the hash that runs on any form of the round.
///
/// A closure cannot be generic, and a form with processor instructions is fast
/// only where the whole piece is compiled for them.
pub(crate) trait Work {
    /// What the work gives.
    type Output;

    /// Does the work.
    fn run<A: Aes>(self, aes: A) -> Self::Output;
}

/// Doubles an element of GF(2^8), whose modulus is x^8 + x^4 + x^3 + x + 1
/// (FIPS 197, section 4.2.1).
const fn double(element: u8) -> u8 {
    (element << 1) ^ if element & 0x80 == 0 { 0 } else { 0x1b }
}

/// `SubBytes` for every byte (FIPS 197, section 5.1.1): the inverse in GF(2^8),
/// with zero for zero, and the affine map over GF(2).
const fn substitutions() -> [u8; 256] {
    // The element 3 generates all 255 elements but zero, so the inverse of its
    // power n is its power 255 − n.
    let mut powers = [1_u8; 256];
    let mut n = 1;
    while n < 256 {
        powers[n] = powers[n - 1] ^ double(powers[n - 1]);
        n += 1;
    }
    let mut substitutions = [0x63; 256];
    let mut n = 0;
    while n < 255 {
        let inverse = powers[255 - n];
        substitutions[powers[n] as usize] = 0x63
            ^ inverse
            ^ inverse.rotate_left(1)
            ^ inverse.rotate_left(2)
            ^ inverse.rotate_left(3)
            ^ inverse.rotate_left(4);
        n += 1;
    }
    substitutions
}

/// For each byte in one row of the state, the column that `SubBytes` and
/// `MixColumns` make of it. Row 0 stands in the lowest byte.
///
/// The matrix of `MixColumns` is circulant, so the column for row `r` is that for
/// row 0, moved down by `r` rows.
const fn columns(row: u32) -> [u32; 256] {
    let substitutions = substitutions();
    let mut columns = [0; 256];
    let mut byte = 0;
    while byte < 256 {
        let one = substitutions[byte];
        let two = double(one);
        columns[byte] = u32::from_le_bytes([two, one, one, two ^ one]).rotate_left(8 * row);
        byte += 1;
    }
    columns
}

/// The tables of the four rows, 4,096 bytes in all.
static COLUMNS: [[u32; 256]; 4] = [columns(0), columns(1), columns(2), columns(3)];

/// The round on tables, which every processor can run.
#[derive(Clone, Copy)]
pub(crate) struct Table;

impl Aes for Table {
    /// The four columns, with row 0 in the lowest byte of each.
    type Block = [u32; 4];

    #[inline]
    #[expect(
        clippy::cast_possible_truncation,
        reason = "each cast takes one column"
    )]
    fn block(self, low: u64, high: u64) -> [u32; 4] {
        [
            low as u32,
            (low >> 32) as u32,
            high as u32,
            (high >> 32) as u32,
        ]
    }

    #[inline]
    fn words(self, [a, b, c, d]: [u32; 4]) -> (u64, u64) {
        let word = |low, high| u64::from(low) | u64::from(high) << 32;
        (word(a, b), word(c, d))
    }

    #[inline]
    fn xor(self, a: [u32; 4], b: [u32; 4]) -> [u32; 4] {
        [a[0] ^ b[0], a[1] ^ b[1], a[2] ^ b[2], a[3] ^ b[3]]
    }

    #[inline]
    fn round(self, [a, b, c, d]: [u32; 4], key: [u32; 4]) -> [u32; 4] {
        // ShiftRows takes row r of an output column from the column r places on.
        let column = |rows: [u32; 4]| {
            COLUMNS[0][rows[0].to_le_bytes()[0] as usize]
                ^ COLUMNS[1][rows[1].to_le_bytes()[1] as usize]
                ^ COLUMNS[2][rows[2].to_le_bytes()[2] as usize]
                ^ COLUMNS[3][rows[3].to_le_bytes()[3] as usize]
        };
        let mixed = [
            column([a, b, c, d]),
            column([b, c, d, a]),
            column([c, d, a, b]),
            column([d, a, b, c]),
        ];
        self.xor(mixed, key)
    }

    #[inline]
    fn run<W: Work>(self, work: W) -> W::Output {
        work.run(self)
    }
}

#[cfg(test)]
mod tests {
    use super::{Aes, Table};
    use crate::slice::words;

    /// The first round of the example in FIPS 197, appendix B, whose sixteen
    /// bytes reach each row and column.
    #[test]
    fn the_round_is_that_of_the_standard() {
        let block = |bytes: u128| {
            let (low, high) = words(bytes.to_be_bytes());
            Table.block(low, high)
        };
        let start = block(0x193d_e3be_a0f4_e22b_9ac6_8d2a_e9f8_4808);
        let key = block(0xa0fa_fe17_8854_2cb1_23a3_3939_2a6c_7605);
        let end = block(0xa49c_7ff2_689f_352b_6b5b_ea43_026a_5049);
        assert_eq!(Table.round(start, key), end);
    }
}
