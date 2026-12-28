// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! AES-256 (FIPS 197) from logical operations on bit planes.
//!
//! Plane `i` holds bit `i` of every byte of several blocks, so one pass of the
//! S-box circuit serves all of them. There is no table and no branch on data:
//! the time depends on the number of blocks alone.
//!
//! One `u64` of a plane holds four blocks. The byte in row `r` and column `c` of
//! block `b` has its bit at `16 r + 4 c + b`, so a row is a field of 16 bits.
//! `ShiftRows` rotates row `r` by `r` columns, which is `4 r` bits of its field.
//!
//! # The rounds without `ShiftRows`
//!
//! Let `S` be the state after round `k` and `R` the step `ShiftRows`. The
//! code holds `T = R⁻ᵏ(S)` in its place. `SubBytes` works on single bytes and so
//! commutes with `R`, and the round `S ← M(R(SubBytes(S))) + K` becomes
//! `T ← R⁻ᵏ M Rᵏ (SubBytes(T)) + R⁻ᵏ(K)`. The step `M`, `MixColumns`, adds bytes
//! of rows `r`, `r+1`, `r+2` and `r+3` in one column. Between `R⁻ᵏ` and `Rᵏ` it
//! takes the byte of row `r+j` from the column `j k` further on, in every row
//! alike. That is one rotation of the plane and one inside its fields. The keys
//! are stored as `R⁻ᵏ(K)`. The last round has no `MixColumns`, so `R¹⁴ = R²` puts
//! the state right before its key.

use core::array::from_fn;
use core::hint::black_box;

use thin_rust_block::SecretArray;

/// The rounds of AES with a key of 256 bits.
const ROUNDS: usize = 14;

/// The planes of `4 LANES` blocks: one word of a plane holds four of them.
type State<const LANES: usize> = [[u64; LANES]; 8];

/// The lowest bit of every four, the place of the first block.
const FIRST: u64 = 0x1111_1111_1111_1111;

/// The round keys as planes of four equal blocks. Four bits of a plane are the same, so
/// word `w` keeps the first of them for plane `4 w + j` in the bit `j` of the four.
///
/// Those behind `SubBytes` carry the constant `0x63` of that step, which
/// `ShiftRows` and `MixColumns` leave as it is.
#[derive(Default)]
pub(crate) struct Schedule(SecretArray<[u64; 2], { ROUNDS + 1 }>);

impl Schedule {
    /// The key expansion of FIPS 197, section 5.2, in the place where the keys stay.
    pub(crate) fn expand(&mut self, key: &[u8; 32]) {
        let mut words = SecretArray::default();
        expand(key, &mut words);
        let keys = words.as_chunks::<4>().0;
        for (round, (halves, key)) in self.0.iter_mut().zip(keys).enumerate() {
            *halves = [0; 2];
            // Only the bits of the first block stay.
            for (bit, mut plane) in pack(&[*key, [0; 4], [0; 4], [0; 4]])
                .into_iter()
                .enumerate()
            {
                if round > 0 && 0x63 >> bit & 1 == 1 {
                    plane = !plane;
                }
                // The state is itself again after the last round.
                plane = shift_rows_back(plane, if round == ROUNDS { 0 } else { round });
                halves[bit / 4] |= (plane & FIRST) << (bit % 4);
            }
        }
    }

    /// The planes of the key of one round.
    #[inline]
    fn planes(&self, round: usize) -> [u64; 8] {
        let four = |bits: u64| (bits & FIRST) * 0xf;
        let [low, high] = self.0[round];
        [
            four(low),
            four(low >> 1),
            four(low >> 2),
            four(low >> 3),
            four(high),
            four(high >> 1),
            four(high >> 2),
            four(high >> 3),
        ]
    }

    /// Encrypts the blocks, each the little-endian number of its bytes. The work
    /// depends on `LANES` alone.
    #[inline]
    pub(crate) fn encrypt<const LANES: usize>(&self, blocks: &mut [[u128; 4]; LANES]) {
        let mut state: State<LANES> = [[0; LANES]; 8];
        let first = self.planes(0);
        for (lane, blocks) in blocks.iter().enumerate() {
            let words = pack(&blocks.map(columns));
            for ((plane, word), key) in state.iter_mut().zip(words).zip(first) {
                plane[lane] = word ^ key;
            }
        }
        for number in 1..ROUNDS {
            let keys = self.planes(number);
            match number % 4 {
                0 => round(&mut state, keys, mix::<0>),
                1 => round(&mut state, keys, mix::<1>),
                2 => round(&mut state, keys, mix::<2>),
                _ => round(&mut state, keys, mix::<3>),
            }
        }
        round(&mut state, self.planes(ROUNDS), |state| {
            state.map(shift_rows_twice)
        });
        for (lane, blocks) in blocks.iter_mut().enumerate() {
            unpack(from_fn(|bit| state[bit][lane]), blocks);
        }
        // The state after the last round is the key stream.
        state = [[0; LANES]; 8];
        black_box(&mut state);
    }
}

/// `SubBytes`, a linear step and the key, on every lane.
///
/// The body is one loop over the lanes without a call or a branch, so the compiler
/// puts several lanes into a vector where the target has them.
#[inline]
fn round<const LANES: usize>(
    state: &mut State<LANES>,
    keys: [u64; 8],
    linear: impl Fn([u64; 8]) -> [u64; 8],
) {
    for lane in 0..LANES {
        let words = linear(substitute(from_fn(|bit| state[bit][lane])));
        for bit in 0..8 {
            state[bit][lane] = words[bit] ^ keys[bit];
        }
    }
}

/// The four columns of a block, each the little-endian number of its bytes.
#[inline]
#[expect(
    clippy::cast_possible_truncation,
    reason = "each cast takes one column"
)]
fn columns(block: u128) -> [u32; 4] {
    from_fn(|column| (block >> (32 * column)) as u32)
}

/// The 60 words of the expanded key, each the little-endian number of its bytes.
fn expand(key: &[u8; 32], words: &mut [u32; 60]) {
    for (word, bytes) in words.iter_mut().zip(key.as_chunks::<4>().0) {
        *word = u32::from_le_bytes(*bytes);
    }
    for i in 8..60 {
        let last: u32 = words[i - 1];
        let mixed = match i % 8 {
            // `RotWord` moves each byte one place down, and `Rcon` is a power of
            // two in the first byte.
            0 => substitute_word(last.rotate_right(8)) ^ 1 << (i / 8 - 1),
            4 => substitute_word(last),
            _ => last,
        };
        words[i] = words[i - 8] ^ mixed;
    }
}

/// `SubWord`, on planes that hold bit `i` of byte `k` at `8 k`.
#[expect(clippy::cast_possible_truncation, reason = "the upper half is zero")]
fn substitute_word(word: u32) -> u32 {
    let word = u64::from(word);
    let planes = substitute(from_fn(|bit| word >> bit & 0x0101_0101));
    let joined = planes.iter().rev().fold(0, |all, plane| all << 1 | plane);
    joined as u32 ^ 0x6363_6363
}

/// Puts zeros between the bytes of a word.
#[inline]
fn spread(word: u32) -> u64 {
    let word = u64::from(word);
    let halves = (word | word << 16) & 0x0000_ffff_0000_ffff;
    (halves | halves << 8) & 0x00ff_00ff_00ff_00ff
}

/// The inverse of [`spread`]. The other bytes of `wide` do not count.
#[inline]
#[expect(clippy::cast_possible_truncation, reason = "the upper half is a copy")]
fn gather(wide: u64) -> u32 {
    let bytes = wide & 0x00ff_00ff_00ff_00ff;
    let halves = (bytes | bytes >> 8) & 0x0000_ffff_0000_ffff;
    (halves | halves >> 16) as u32
}

/// The planes of four blocks.
///
/// Word `b + 4 c` starts with byte `2 r + h` from row `r` and column `c + 2 h` of
/// block `b`. The transposition moves bit `i` of byte `k` in word `j` to bit
/// `8 k + j` of plane `i`, which is `16 r + 4 (c + 2 h) + b`.
#[inline]
fn pack(blocks: &[[u32; 4]; 4]) -> [u64; 8] {
    transpose(from_fn(|word| {
        let (block, column) = (&blocks[word % 4], word / 4);
        spread(block[column]) | spread(block[column + 2]) << 8
    }))
}

/// Writes the four blocks of the planes.
#[inline]
fn unpack(planes: [u64; 8], blocks: &mut [u128; 4]) {
    let words = transpose(planes);
    for (number, block) in blocks.iter_mut().enumerate() {
        let (even, odd) = (words[number], words[number + 4]);
        *block = [odd >> 8, even >> 8, odd, even]
            .iter()
            .fold(0, |all, &column| all << 32 | u128::from(gather(column)));
    }
}

/// Exchanges bit `i` of each byte in word `j` with bit `j` of that byte in word `i`.
#[inline]
fn transpose(mut words: [u64; 8]) -> [u64; 8] {
    for (distance, mask) in [
        (1, 0x5555_5555_5555_5555),
        (2, 0x3333_3333_3333_3333),
        (4, 0x0f0f_0f0f_0f0f_0f0f),
    ] {
        for low in (0..8).filter(|word| word & distance == 0) {
            let high = low + distance;
            let changed = (words[low] >> distance ^ words[high]) & mask;
            words[high] ^= changed;
            words[low] ^= changed << distance;
        }
    }
    words
}

/// `ShiftRows` backwards, `times` times: row `r` turns by `r` columns each time.
fn shift_rows_back(plane: u64, times: usize) -> u64 {
    let mut rows = 0;
    for row in 0..4 {
        let field = plane >> (16 * row) & 0xffff;
        let turn = 4 * (row * times % 4);
        rows |= ((field << turn | field >> (16 - turn)) & 0xffff) << (16 * row);
    }
    rows
}

/// `ShiftRows` twice: rows 1 and 3 turn by two columns.
#[inline]
fn shift_rows_twice(plane: u64) -> u64 {
    let changed = (plane >> 8 ^ plane) & 0x00ff_0000_00ff_0000;
    plane ^ changed ^ changed << 8
}

/// Moves the byte that stands `ROWS` rows and `COLUMNS` columns further on to each
/// place.
#[inline]
const fn further<const ROWS: u32, const COLUMNS: u32>(plane: u64) -> u64 {
    let word = plane.rotate_right(16 * ROWS);
    let stay = 0x0001_0001_0001_0001 * (0xffff >> (4 * COLUMNS));
    if COLUMNS == 0 {
        word
    } else {
        word >> (4 * COLUMNS) & stay | word << (16 - 4 * COLUMNS) & !stay
    }
}

/// Multiply each byte by x in the field of FIPS 197.
#[inline]
fn double([s0, s1, s2, s3, s4, s5, s6, s7]: [u64; 8]) -> [u64; 8] {
    [s7, s0 ^ s7, s1, s2 ^ s7, s3 ^ s7, s4, s5, s6]
}

impl Schedule {
    /// Undo each transformed round using its original key, which already
    /// includes the affine constant. The last shift is its own inverse.
    pub(crate) fn decrypt<const LANES: usize>(&self, blocks: &mut [[u128; 4]; LANES]) {
        let mut state: State<LANES> = [[0; LANES]; 8];
        for (lane, group) in blocks.iter().enumerate() {
            for (plane, word) in state.iter_mut().zip(pack(&group.map(columns))) {
                plane[lane] = word;
            }
        }
        for number in (1..=ROUNDS).rev() {
            let keys = self.planes(number);
            for lane in 0..LANES {
                let words = from_fn(|bit| state[bit][lane] ^ keys[bit]);
                let unmixed = match number {
                    ROUNDS => words.map(shift_rows_twice),
                    _ => match number % 4 {
                        0 => unmix::<0>(words),
                        1 => unmix::<1>(words),
                        2 => unmix::<2>(words),
                        _ => unmix::<3>(words),
                    },
                };
                // substitute = A ∘ inversion, so its inverse is A⁻¹ ∘ substitute ∘ A⁻¹.
                let plain = inverse_linear(substitute(inverse_linear(unmixed)));
                for (plane, word) in state.iter_mut().zip(plain) {
                    plane[lane] = word;
                }
            }
        }
        let first = self.planes(0);
        for (lane, group) in blocks.iter_mut().enumerate() {
            unpack(from_fn(|bit| state[bit][lane] ^ first[bit]), group);
        }
        state = [[0; LANES]; 8];
        black_box(&mut state);
    }
}

/// The inverse of the linear part of the affine map in FIPS 197 section 5.1.1.
#[inline]
fn inverse_linear(x: [u64; 8]) -> [u64; 8] {
    from_fn(|i| x[(i + 7) % 8] ^ x[(i + 5) % 8] ^ x[(i + 2) % 8])
}

/// `MixColumns` has order four. Its square adds four times the difference
/// from the opposite row to each byte in the same transformed column.
#[inline]
fn unmix<const TURN: u32>(state: [u64; 8]) -> [u64; 8] {
    let opposite = state.map(if TURN.is_multiple_of(2) {
        further::<2, 0>
    } else {
        further::<2, 2>
    });
    let correction = double(double(from_fn(|i| state[i] ^ opposite[i])));
    mix::<TURN>(from_fn(|i| state[i] ^ correction[i]))
}

/// `MixColumns` where a column goes `TURN` places on with each row.
///
/// With `u = s_r + s_{r+1}`, the new row is `2 u + s_{r+1} + u_{r+2}`.
#[inline]
fn mix<const TURN: u32>(state: [u64; 8]) -> [u64; 8] {
    let next = state.map(match TURN {
        0 => further::<1, 0>,
        1 => further::<1, 1>,
        2 => further::<1, 2>,
        _ => further::<1, 3>,
    });
    let sums: [u64; 8] = from_fn(|bit| state[bit] ^ next[bit]);
    let far = sums.map(if TURN.is_multiple_of(2) {
        further::<2, 0>
    } else {
        further::<2, 2>
    });
    // Twice a byte moves its bits up, and bit 7 comes back as `0x1b`.
    let doubled = double(sums);
    from_fn(|bit| doubled[bit] ^ next[bit] ^ far[bit])
}

/// `SubBytes` without the constant `0x63`, on planes from bit 0 to bit 7.
///
/// Every byte is a sum `a + b`, with `a` in one and `b` in another multiple of the
/// subfield GF(16) of GF(256). Its inverse is `x¹⁶ / x¹⁷`: the power 16 is linear
/// over GF(2), and `x¹⁷`, the norm, lies in GF(16). So the inverse is the inverse of
/// the norm times each half. The norm is the product of the halves plus squares,
/// which are linear. The same step inverts the norm over GF(4), where the inverse is
/// the square. Each product of two elements splits into products of their
/// coordinates and of the sums of their coordinates: nine for GF(16) and three for
/// GF(4).
///
/// The bases of the halves and of the subfields are those of the sparsest form
/// that a search over all of them found, and sums that occur twice are formed once.
/// The circuit has 36 `and` and 88 `xor`. A test compares it with the definition on
/// every byte.
#[inline]
#[expect(clippy::too_many_lines, reason = "one gate stands on each line")]
const fn substitute(planes: [u64; 8]) -> [u64; 8] {
    let [x0, x1, x2, x3, x4, x5, x6, x7] = planes;
    // The coordinates of a and b, their sums, and the squares in the norm.
    let t1 = x1 ^ x4;
    let t2 = x3 ^ x6;
    let t3 = x0 ^ x7;
    let t4 = x2 ^ t2;
    let t5 = t1 ^ t3;
    let t6 = x1 ^ x5;
    let t7 = x6 ^ t1;
    let t8 = x5 ^ t5;
    let t9 = t2 ^ t6;
    let t10 = x2 ^ t7;
    let t11 = x0 ^ t4;
    let t12 = x3 ^ t3;
    let t13 = x4 ^ x5;
    let t14 = x5 ^ t10;
    let t15 = t4 ^ t8;
    let t16 = x3 ^ t1;
    let t17 = t3 ^ t4;
    let t18 = t11 ^ t13;
    let t19 = x7 ^ t9;
    let t20 = x2 ^ t5;
    let t21 = t1 ^ t2;
    let t22 = x2 ^ t6;
    let t23 = x1 ^ t12;
    let t24 = x0 ^ t7;
    // The product a b.
    let p1 = t12 & t11;
    let p2 = t14 & x7;
    let p3 = t15 & t17;
    let p4 = t16 & t18;
    let p5 = t10 & t19;
    let p6 = t4 & t20;
    let p7 = t5 & t13;
    let p8 = x5 & t9;
    let p9 = t8 & t21;
    // The norm in GF(16), as two coordinates in GF(4) with their sums.
    let n1 = p2 ^ p7;
    let n2 = p3 ^ p8;
    let n3 = p1 ^ x6;
    let n4 = p9 ^ n3;
    let n5 = t22 ^ n1;
    let n6 = p6 ^ t23;
    let n7 = p4 ^ t24;
    let n8 = p1 ^ n7;
    let n9 = p3 ^ n6;
    let n10 = p2 ^ p5;
    let n11 = n2 ^ n4;
    let n12 = n2 ^ n5;
    let n13 = n4 ^ n5;
    let n14 = n9 ^ n10;
    let n15 = n8 ^ n10;
    let n16 = n8 ^ n9;
    // The inverse of the norm of that in GF(4).
    let m1 = n11 & n14;
    let m2 = n12 & n15;
    let m3 = n13 & n16;
    let m4 = n11 ^ n15;
    let m5 = m2 ^ n13;
    let m6 = m1 ^ m4;
    let m7 = n14 ^ m5;
    let m8 = m3 ^ m7;
    let m9 = m3 ^ m6;
    let m10 = m6 ^ m7;
    // The inverse of the norm in GF(16), with its sums.
    let d1 = n11 & m8;
    let d2 = n12 & m9;
    let d3 = n13 & m10;
    let d4 = n14 & m8;
    let d5 = n15 & m9;
    let d6 = n16 & m10;
    let d7 = d2 ^ d3;
    let d8 = d4 ^ d5;
    let d9 = d4 ^ d6;
    let d10 = d5 ^ d6;
    let d11 = d1 ^ d3;
    let d12 = d1 ^ d2;
    let d13 = d7 ^ d9;
    let d14 = d10 ^ d12;
    let d15 = d8 ^ d11;
    // The two halves of the inverse.
    let h1 = t12 & d13;
    let h2 = t14 & d14;
    let h3 = t15 & d15;
    let h4 = t16 & d7;
    let h5 = t10 & d12;
    let h6 = t4 & d11;
    let h7 = t5 & d9;
    let h8 = x5 & d10;
    let h9 = t8 & d8;
    let h10 = t11 & d13;
    let h11 = x7 & d14;
    let h12 = t17 & d15;
    let h13 = t18 & d7;
    let h14 = t19 & d12;
    let h15 = t20 & d11;
    let h16 = t13 & d9;
    let h17 = t9 & d10;
    let h18 = t21 & d8;
    // The affine map, without its constant.
    let s1 = h15 ^ h18;
    let s2 = h10 ^ h14;
    let s3 = h7 ^ s1;
    let s4 = h1 ^ s3;
    let s5 = h9 ^ s4;
    let s6 = h5 ^ h6;
    let s7 = s5 ^ s6;
    let s8 = h11 ^ s2;
    let s9 = h3 ^ s7;
    let s10 = h12 ^ h16;
    let s11 = h8 ^ h13;
    let s12 = s9 ^ s10;
    let s13 = h17 ^ s8;
    let s14 = s2 ^ s12;
    let s15 = h10 ^ h11 ^ h16 ^ h18;
    let s16 = s1 ^ s2 ^ s10;
    let s17 = h2 ^ s5 ^ s13;
    let s18 = h11 ^ h13 ^ s12;
    let s19 = s9 ^ s13;
    let s20 = h7 ^ s6 ^ s8 ^ s11;
    let s21 = h3 ^ h4 ^ h5 ^ h17 ^ s4 ^ s11;
    [s14, s15, s16, s17, s18, s19, s20, s21]
}

#[cfg(test)]
pub(crate) mod tests {
    use std::vec::Vec;

    use thin_rust_testkit::rng::Xoshiro256;

    use super::{Schedule, expand, substitute_word};

    /// The product in GF(256) by its definition, FIPS 197, section 4.2.
    fn product(a: u8, b: u8) -> u8 {
        let double = |a: u8| a << 1 ^ if a >= 0x80 { 0x1b } else { 0 };
        let powers = core::iter::successors(Some(a), |&a| Some(double(a)));
        powers.zip(0..8).fold(0, |sum, (a, bit)| {
            sum ^ if b >> bit & 1 == 1 { a } else { 0 }
        })
    }

    /// The S-box by its definition, FIPS 197, section 5.1.1.
    fn s_box(byte: u8) -> u8 {
        let inverse = (0..=u8::MAX).find(|&other| product(byte, other) == 1);
        let inverse = inverse.unwrap_or(0);
        (0..5).fold(0x63, |sum, turn| sum ^ inverse.rotate_left(turn))
    }

    /// The key expansion and the cipher step by step on bytes, FIPS 197, sections
    /// 5.1 and 5.2, for a key of 16 or 32 bytes.
    pub(crate) fn cipher(key: &[u8], block: [u8; 16]) -> [u8; 16] {
        let table: Vec<u8> = (0..=u8::MAX).map(s_box).collect();
        let sub = |byte: u8| table[usize::from(byte)];
        let words = key.len() / 4;
        let rounds = words + 6;
        let mut keys: Vec<[u8; 4]> = key.as_chunks::<4>().0.to_vec();
        let mut constant = 1;
        for i in words..4 * (rounds + 1) {
            let mut word = keys[i - 1];
            if i % words == 0 {
                word.rotate_left(1);
                word = word.map(sub);
                word[0] ^= constant;
                constant = product(constant, 2);
            } else if words > 6 && i % words == 4 {
                word = word.map(sub);
            }
            keys.push(core::array::from_fn(|j| word[j] ^ keys[i - words][j]));
        }
        let keys = keys.as_flattened().as_chunks::<16>().0;
        let mut state: [u8; 16] = core::array::from_fn(|i| block[i] ^ keys[0][i]);
        for (round, key) in keys.iter().enumerate().skip(1) {
            let moved: [u8; 16] = core::array::from_fn(|i| sub(state[(i + 4 * (i % 4)) % 16]));
            state = core::array::from_fn(|i| {
                let at = |row: usize| moved[i / 4 * 4 + (i + row) % 4];
                let mixed = product(at(0), 2) ^ product(at(1), 3) ^ at(2) ^ at(3);
                key[i] ^ if round == rounds { at(0) } else { mixed }
            });
        }
        state
    }

    #[test]
    fn the_circuit_is_the_s_box_on_every_byte() {
        for byte in 0..=u8::MAX {
            let word = u32::from_le_bytes([byte, !byte, 0, byte]);
            let expected = [byte, !byte, 0, byte].map(s_box);
            assert_eq!(substitute_word(word).to_le_bytes(), expected);
        }
    }

    /// FIPS 197, appendix A.3: the first two and the last four words after the key,
    /// and the word of each further use of the round constant.
    #[test]
    fn the_key_expansion_gives_the_words_of_the_standard() {
        let key = 0x603d_eb10_15ca_71be_2b73_aef0_857d_7781_u128.to_be_bytes();
        let rest = 0x1f35_2c07_3b61_08d7_2d98_10a3_0914_dff4_u128.to_be_bytes();
        let mut whole = [0; 32];
        whole[..16].copy_from_slice(&key);
        whole[16..].copy_from_slice(&rest);
        let mut words = [0; 60];
        expand(&whole, &mut words);
        for (at, word) in [
            (8, 0x9ba3_5411_u32),
            (9, 0x8e69_25af),
            (12, 0xa8b0_9c1a),
            (16, 0xd59a_ecb8),
            (24, 0x812c_81ad),
            (32, 0x6800_7bac),
            (40, 0xde13_6967),
            (48, 0x749c_47ab),
            (56, 0xfe48_90d1),
            (57, 0xe618_8d0b),
            (58, 0x046d_f344),
            (59, 0x706c_631e),
        ] {
            assert_eq!(words[at].swap_bytes(), word, "word {at}");
        }
    }

    /// The step-by-step cipher gives the example of FIPS 197, appendix B, and the
    /// planes give what it gives, for a different block in every place.
    #[test]
    fn the_planes_encrypt_as_the_standard_states() {
        let key = 0x2b7e_1516_28ae_d2a6_abf7_1588_09cf_4f3c_u128.to_be_bytes();
        let input = 0x3243_f6a8_885a_308d_3131_98a2_e037_0734_u128.to_be_bytes();
        let output = 0x3925_841d_02dc_09fb_dc11_8597_196a_0b32_u128.to_be_bytes();
        assert_eq!(cipher(&key, input), output);

        let mut rng = Xoshiro256::from_seed(0x0061_6573);
        for _ in 0..4 {
            let key: [u8; 32] = core::array::from_fn(|_| rng.next_u64().to_le_bytes()[0]);
            let blocks = [(); 3].map(|()| {
                [(); 4].map(|()| u128::from(rng.next_u64()) << 64 | u128::from(rng.next_u64()))
            });
            let mut found = blocks;
            let mut schedule = Schedule::default();
            schedule.expand(&key);
            schedule.encrypt(&mut found);
            let expected = blocks.map(|four| four.map(|block| cipher(&key, block.to_le_bytes())));
            assert_eq!(found.map(|four| four.map(u128::to_le_bytes)), expected);
        }
    }
}
