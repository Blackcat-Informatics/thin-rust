// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The base path: slicing-by-16 over tables generated from the polynomial.

use core::hint::black_box;

use crate::POLYNOMIAL;

/// The polynomial without `x^32`, bit-reversed: the reflected form the
/// byte-at-a-time recurrence shifts right through.
#[expect(
    clippy::cast_possible_truncation,
    reason = "the term x^32 is left out of the reflected form"
)]
pub(crate) const REFLECTED: u32 = (POLYNOMIAL as u32).reverse_bits();

/// `TABLES[0][b]` is the register after one byte `b` from a zero register;
/// `TABLES[k][b]` is the effect of `b` followed by `k` zero bytes.
static TABLES: [[u32; 256]; 16] = tables();

#[expect(
    clippy::cast_possible_truncation,
    reason = "a table index is below 256"
)]
const fn tables() -> [[u32; 256]; 16] {
    let mut tables = [[0u32; 256]; 16];
    let mut byte = 0;
    while byte < 256 {
        let mut register = byte as u32;
        let mut bit = 0;
        while bit < 8 {
            register = if register & 1 == 1 {
                (register >> 1) ^ REFLECTED
            } else {
                register >> 1
            };
            bit += 1;
        }
        tables[0][byte] = register;
        byte += 1;
    }
    let mut k = 1;
    while k < 16 {
        let mut byte = 0;
        while byte < 256 {
            let previous = tables[k - 1][byte];
            tables[k][byte] = (previous >> 8) ^ tables[0][(previous & 0xff) as usize];
            byte += 1;
        }
        k += 1;
    }
    tables
}

/// The table-driven register update over any number of bytes. `register` is
/// the raw register, with no initial value or final complement applied here.
///
/// `black_box` keeps the lookups of a step in groups of four. Joined into one
/// sum, all of them wait for the register of the step before, and for AVX-512
/// the compiler turns the sixteen loads into slow gathers.
pub(crate) fn update(mut register: u32, data: &[u8]) -> u32 {
    let t = &TABLES;
    let (chunks, tail) = data.as_chunks::<16>();
    for chunk in chunks {
        let head = register ^ u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
        let early = t[15][(head & 0xff) as usize]
            ^ t[14][((head >> 8) & 0xff) as usize]
            ^ t[13][((head >> 16) & 0xff) as usize]
            ^ t[12][(head >> 24) as usize];
        let middle = t[11][usize::from(chunk[4])]
            ^ t[10][usize::from(chunk[5])]
            ^ t[9][usize::from(chunk[6])]
            ^ t[8][usize::from(chunk[7])];
        let late = t[7][usize::from(chunk[8])]
            ^ t[6][usize::from(chunk[9])]
            ^ t[5][usize::from(chunk[10])]
            ^ t[4][usize::from(chunk[11])];
        let last = t[3][usize::from(chunk[12])]
            ^ t[2][usize::from(chunk[13])]
            ^ t[1][usize::from(chunk[14])]
            ^ t[0][usize::from(chunk[15])];
        register = early ^ black_box(middle) ^ black_box(late) ^ black_box(last);
    }
    // At most one step of eight bytes and one of four precede the last bytes.
    let (eights, tail) = tail.as_chunks::<8>();
    for chunk in eights {
        let head = register ^ u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
        let early = t[7][(head & 0xff) as usize]
            ^ t[6][((head >> 8) & 0xff) as usize]
            ^ t[5][((head >> 16) & 0xff) as usize]
            ^ t[4][(head >> 24) as usize];
        let late = t[3][usize::from(chunk[4])]
            ^ t[2][usize::from(chunk[5])]
            ^ t[1][usize::from(chunk[6])]
            ^ t[0][usize::from(chunk[7])];
        register = early ^ black_box(late);
    }
    let (fours, tail) = tail.as_chunks::<4>();
    for chunk in fours {
        let head = register ^ u32::from_le_bytes(*chunk);
        register = t[3][(head & 0xff) as usize]
            ^ t[2][((head >> 8) & 0xff) as usize]
            ^ t[1][((head >> 16) & 0xff) as usize]
            ^ t[0][(head >> 24) as usize];
    }
    for &byte in tail {
        register = t[0][((register ^ u32::from(byte)) & 0xff) as usize] ^ (register >> 8);
    }
    register
}
