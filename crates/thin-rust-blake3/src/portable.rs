// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The constants of the specification and the compression function on the
//! general registers.

use core::hint::black_box;

use crate::kernel::Single;

/// Eight words: a chaining value, or a key.
pub(crate) type Words = [u32; 8];
/// One block of a message.
pub(crate) type Block = [u8; BLOCK_LEN];

/// The length of a block in bytes.
pub(crate) const BLOCK_LEN: usize = 64;
/// The length of a chunk in bytes.
pub(crate) const CHUNK_LEN: usize = 1024;

/// The initial value of the unkeyed mode, table 1 of the specification.
pub(crate) const IV: Words = [
    0x6a09_e667,
    0xbb67_ae85,
    0x3c6e_f372,
    0xa54f_f53a,
    0x510e_527f,
    0x9b05_688c,
    0x1f83_d9ab,
    0x5be0_cd19,
];

/// The domain flags, table 3 of the specification.
pub(crate) mod flag {
    pub(crate) const CHUNK_START: u32 = 1;
    pub(crate) const CHUNK_END: u32 = 2;
    pub(crate) const PARENT: u32 = 4;
    pub(crate) const ROOT: u32 = 8;
    pub(crate) const KEYED_HASH: u32 = 16;
    pub(crate) const DERIVE_KEY_CONTEXT: u32 = 32;
    pub(crate) const DERIVE_KEY_MATERIAL: u32 = 64;
}

/// The index of each message word in each of the seven rounds: the permutation
/// of table 2 of the specification, applied once more in every round.
pub(crate) const SCHEDULE: [[usize; 16]; 7] = {
    let permutation = [2, 6, 3, 10, 7, 0, 4, 13, 1, 11, 12, 5, 9, 14, 15, 8];
    let mut rounds = [[0; 16]; 7];
    let mut round = 0;
    while round < 7 {
        let mut word = 0;
        while word < 16 {
            rounds[round][word] = if round == 0 {
                word
            } else {
                rounds[round - 1][permutation[word]]
            };
            word += 1;
        }
        round += 1;
    }
    rounds
};

/// Runs the seven rounds. `$mix!(a, b, c, d, x, y)` is the quarter round on
/// the state words of these numbers with the message words of these numbers.
///
/// The rounds are written out, so every index is a constant in each of them.
macro_rules! rounds {
    ($mix:ident) => {
        $crate::portable::rounds!(@each $mix: 0 1 2 3 4 5 6);
    };
    (@each $mix:ident: $($round:literal)+) => {$({
        const S: [usize; 16] = $crate::portable::SCHEDULE[$round];
        $mix!(0, 4, 8, 12, S[0], S[1]);
        $mix!(1, 5, 9, 13, S[2], S[3]);
        $mix!(2, 6, 10, 14, S[4], S[5]);
        $mix!(3, 7, 11, 15, S[6], S[7]);
        $mix!(0, 5, 10, 15, S[8], S[9]);
        $mix!(1, 6, 11, 12, S[10], S[11]);
        $mix!(2, 7, 8, 13, S[12], S[13]);
        $mix!(3, 4, 9, 14, S[14], S[15]);
    })+};
}
pub(crate) use rounds;

/// The little-endian words of `4 * N` bytes: of a block, a key or a chaining
/// value.
#[inline]
pub(crate) fn words<const N: usize>(bytes: &[u8]) -> [u32; N] {
    let (words, _) = bytes.as_chunks::<4>();
    core::array::from_fn(|word| u32::from_le_bytes(words[word]))
}

/// The low and the high word of a counter.
#[inline]
#[expect(clippy::cast_possible_truncation, reason = "each half is wanted")]
pub(crate) const fn halves(counter: u64) -> [u32; 2] {
    [counter as u32, (counter >> 32) as u32]
}

/// The rotation of a word on the general registers.
pub(crate) trait Rotate {
    /// `value` rotated right by `N` bits.
    fn right<const N: u32>(value: u32) -> u32;

    /// Called once between the rounds and the output.
    fn part(_: &mut [u32; 16]) {}
}

/// The rotation of the standard library.
enum Plain {}

impl Rotate for Plain {
    #[inline]
    fn right<const N: u32>(value: u32) -> u32 {
        value.rotate_right(N)
    }

    /// Four words go through a barrier where the build target has a vector
    /// rotation. Without it the compiler joins the four quarter rounds of a step
    /// into vectors there, and the function takes up to half as much time again.
    #[inline]
    fn part(v: &mut [u32; 16]) {
        if cfg!(target_feature = "avx512vl") {
            for word in [0, 4, 8, 12] {
                v[word] = black_box(v[word]);
            }
        }
    }
}

/// One compression at a time on the general registers, in safe code.
pub(crate) const SINGLE: Single = single::<Plain>();

/// One compression at a time on the general registers with this rotation.
pub(crate) const fn single<R: Rotate>() -> Single {
    Single {
        compress: compress::<R, 8>,
        output: compress::<R, 16>,
        absorb: absorb::<R>,
    }
}

/// The first `N` words of the compression function, section 2.2 of the
/// specification: the eight of the next chaining value, or all sixteen.
#[inline]
fn compress<R: Rotate, const N: usize>(
    cv: &Words,
    m: &[u32; 16],
    counter: u64,
    length: u32,
    flags: u32,
) -> [u32; N] {
    let [low, high] = halves(counter);
    let mut v = [0; 16];
    v[..8].copy_from_slice(cv);
    v[8..12].copy_from_slice(&IV[..4]);
    v[12..].copy_from_slice(&[low, high, length, flags]);
    macro_rules! mix {
        ($a:expr, $b:expr, $c:expr, $d:expr, $x:expr, $y:expr) => {
            v[$a] = v[$a].wrapping_add(m[$x]).wrapping_add(v[$b]);
            v[$d] = R::right::<16>(v[$d] ^ v[$a]);
            v[$c] = v[$c].wrapping_add(v[$d]);
            v[$b] = R::right::<12>(v[$b] ^ v[$c]);
            v[$a] = v[$a].wrapping_add(m[$y]).wrapping_add(v[$b]);
            v[$d] = R::right::<8>(v[$d] ^ v[$a]);
            v[$c] = v[$c].wrapping_add(v[$d]);
            v[$b] = R::right::<7>(v[$b] ^ v[$c]);
        };
    }
    rounds!(mix);
    R::part(&mut v);
    core::array::from_fn(|word| match word {
        0..8 => v[word] ^ v[word + 8],
        _ => v[word] ^ cv[word - 8],
    })
}

/// [`Single::absorb`] with this compression.
fn absorb<R: Rotate>(cv: &mut Words, blocks: &[Block], counter: u64, flags: u32, start: u32) {
    absorb_on(compress::<R, 8>, cv, blocks, counter, [flags, start]);
}

/// [`Single::absorb`] with the given compression.
#[inline]
pub(crate) fn absorb_on(
    compress: impl Fn(&Words, &[u32; 16], u64, u32, u32) -> Words,
    cv: &mut Words,
    blocks: &[Block],
    counter: u64,
    [flags, start]: [u32; 2],
) {
    let mut first = start;
    for block in blocks {
        *cv = compress(cv, &words(block), counter, 64, flags | first);
        first = 0;
    }
}
