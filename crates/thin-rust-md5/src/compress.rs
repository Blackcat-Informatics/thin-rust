// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The constants and the four rounds of RFC 1321.

/// The length of a block in bytes.
pub(crate) const BLOCK_LEN: usize = 64;

/// RFC 1321 §3.3: A = 01 23 45 67, B = 89 ab cd ef, C = fe dc ba 98,
/// D = 76 54 32 10, each listed low-order byte first.
pub(crate) const INITIAL: [u32; 4] = [
    u32::from_le_bytes([0x01, 0x23, 0x45, 0x67]),
    u32::from_le_bytes([0x89, 0xab, 0xcd, 0xef]),
    u32::from_le_bytes([0xfe, 0xdc, 0xba, 0x98]),
    u32::from_le_bytes([0x76, 0x54, 0x32, 0x10]),
];

/// RFC 1321 §3.4: the left rotations of each round, repeated every four steps.
const SHIFTS: [[u32; 4]; 4] = [
    [7, 12, 17, 22],
    [5, 9, 14, 20],
    [4, 11, 16, 23],
    [6, 10, 15, 21],
];

/// RFC 1321 §3.4: `T[i]` is the integer part of `4294967296 · |sin(i)|`,
/// `i` in radians, for `i = 1..=64` (stored from zero).
const SINES: [u32; 64] = sine_table();

// The sine table is computed at compile time from its definition, in fixed
// point: a value v is held as v · 2^59 in an i128. The largest product that
// the series forms is a Taylor term of magnitude below 6 times the squared
// argument, which is below 10 after the reduction to [-π, π]. With 59 fraction
// bits it fits, and 27 bits remain beyond the 32 that the table keeps.

const FRAC_BITS: u32 = 59;
const ONE: i128 = 1 << FRAC_BITS;

const fn fixed_mul(a: i128, b: i128) -> i128 {
    (a * b) >> FRAC_BITS
}

/// `arctan(1/n)` by its alternating series `Σ (-1)^k / ((2k+1)·n^(2k+1))`.
const fn arctan_inverse(n: i128) -> i128 {
    let mut power = ONE / n; // 1 / n^(2k+1)
    let mut sum = 0;
    let mut k = 0;
    while power != 0 {
        let term = power / (2 * k + 1);
        sum = if k % 2 == 0 { sum + term } else { sum - term };
        power /= n * n;
        k += 1;
    }
    sum
}

/// π by Machin's formula, `π = 16·arctan(1/5) − 4·arctan(1/239)`.
const fn pi() -> i128 {
    16 * arctan_inverse(5) - 4 * arctan_inverse(239)
}

/// `sin(x)` for `x` in `[-π, π]`, by its Taylor series run until the terms
/// vanish at this precision.
const fn sin_reduced(x: i128) -> i128 {
    let square = fixed_mul(x, x);
    let mut term = x;
    let mut sum = x;
    let mut n = 1;
    while term != 0 {
        term = -fixed_mul(term, square) / ((2 * n) * (2 * n + 1));
        sum += term;
        n += 1;
    }
    sum
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the absolute value of the sine of an integer from 1 to 64 lies between 0 and 1, so 32 bits hold the entry"
)]
const fn sine_table() -> [u32; 64] {
    let pi = pi();
    let two_pi = 2 * pi;
    let mut table = [0u32; 64];
    let mut i = 0;
    while i < 64 {
        // The argument is the integer i + 1 radians, reduced into [-π, π].
        let mut x = (i as i128 + 1) * ONE;
        x -= (x + pi).div_euclid(two_pi) * two_pi;
        let sine = sin_reduced(x).abs();
        // floor(2^32 · |sin|): drop the fraction bits below the 32 kept.
        table[i] = (sine >> (FRAC_BITS - 32)) as u32;
        i += 1;
    }
    table
}

#[inline]
const fn step(a: u32, b: u32, mixed: u32, word: u32, sine: u32, shift: u32) -> u32 {
    b.wrapping_add(
        a.wrapping_add(mixed)
            .wrapping_add(word)
            .wrapping_add(sine)
            .rotate_left(shift),
    )
}

/// RFC 1321 §3.4 over every whole block of `blocks`.
#[expect(
    clippy::many_single_char_names,
    reason = "the working variables have the names of RFC 1321"
)]
pub(crate) fn compress(state: &mut [u32; 4], blocks: &[u8]) {
    for block in blocks.as_chunks::<BLOCK_LEN>().0 {
        let mut x = [0u32; 16];
        for (word, bytes) in x.iter_mut().zip(block.as_chunks::<4>().0) {
            *word = u32::from_le_bytes(*bytes);
        }
        let [mut a, mut b, mut c, mut d] = *state;
        // Each step writes the register in the `a` role; the roles then rotate
        // (ABCD, DABC, CDAB, BCDA), which is the same as renaming the four
        // variables after every step.
        for i in 0..16 {
            let mixed = (b & c) | (!b & d);
            let next = step(a, b, mixed, x[i], SINES[i], SHIFTS[0][i % 4]);
            (a, b, c, d) = (d, next, b, c);
        }
        for i in 16..32 {
            let mixed = (b & d) | (c & !d);
            let next = step(a, b, mixed, x[(1 + 5 * i) % 16], SINES[i], SHIFTS[1][i % 4]);
            (a, b, c, d) = (d, next, b, c);
        }
        for i in 32..48 {
            let mixed = b ^ c ^ d;
            let next = step(a, b, mixed, x[(5 + 3 * i) % 16], SINES[i], SHIFTS[2][i % 4]);
            (a, b, c, d) = (d, next, b, c);
        }
        for i in 48..64 {
            let mixed = c ^ (b | !d);
            let next = step(a, b, mixed, x[(7 * i) % 16], SINES[i], SHIFTS[3][i % 4]);
            (a, b, c, d) = (d, next, b, c);
        }
        state[0] = state[0].wrapping_add(a);
        state[1] = state[1].wrapping_add(b);
        state[2] = state[2].wrapping_add(c);
        state[3] = state[3].wrapping_add(d);
    }
}

#[cfg(test)]
mod tests {
    use super::SINES;

    /// An independent check of the fixed-point series. The sine in double
    /// precision errs by less than one part in 2^52, so its product with 2^32
    /// is within 2^-20 of the exact value. Its integer part is therefore the
    /// entry wherever the product is farther than that from an integer, and
    /// that holds for most of the table.
    #[test]
    fn sine_table_matches_its_definition_in_double_precision() {
        let mut compared = 0;
        for (radians, entry) in (1_u32..).zip(SINES) {
            let scaled = f64::from(radians).sin().abs() * 4_294_967_296.0;
            if (scaled - scaled.round()).abs() > 1.0 / 1_048_576.0 {
                let least = f64::from(entry);
                assert!(least <= scaled && scaled < least + 1.0, "T[{radians}]");
                compared += 1;
            }
        }
        assert!(compared >= 60, "only {compared} entries were compared");
    }
}
