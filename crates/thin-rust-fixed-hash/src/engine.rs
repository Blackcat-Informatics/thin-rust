// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The hash on any form of the AES round.
//!
//! Each piece of [`Work`] is compiled once for the processor instructions. What it
//! consists of has to stand inline in it, since a function between them is
//! compiled without the instructions and would call each one.

#![expect(
    clippy::inline_always,
    reason = "a round that is not inline costs a call in place of one instruction"
)]

use core::hash::{Hash, Hasher};
use core::hint::{black_box, cold_path};

use crate::aes::{Aes, Work};
use crate::fold::fold;
use crate::keys::{
    FIN_M, FIN_X, FINAL_KEY, K_A, LANE_KEY, LANE_START, LEN_M, MERGE_KEY, Pair, SEED,
};
use crate::slice::{pack, words};

/// The methods of [`Hasher`] for a type with a `state`, on the form `$round`.
macro_rules! hasher {
    ($self:ident, $round:expr) => {
        #[inline]
        fn finish(&$self) -> u64 {
            $round.run($crate::engine::Finish(&$self.state))
        }

        #[inline]
        fn write(&mut $self, bytes: &[u8]) {
            let Ok(()) = $round.run($crate::engine::Write {
                state: &mut $self.state,
                bytes,
                progress: &mut |_| Ok::<_, core::convert::Infallible>(()),
            });
        }

        #[inline]
        fn write_u8(&mut $self, value: u8) {
            $self.write_u64(value.into());
        }

        #[inline]
        fn write_u16(&mut $self, value: u16) {
            $self.write_u64(value.into());
        }

        #[inline]
        fn write_u32(&mut $self, value: u32) {
            $self.write_u64(value.into());
        }

        #[inline]
        fn write_u64(&mut $self, value: u64) {
            $round.run($crate::engine::Word(&mut $self.state, value));
        }

        #[inline]
        fn write_u128(&mut $self, value: u128) {
            $round.run($crate::engine::Wide(&mut $self.state, value));
        }

        #[inline]
        fn write_usize(&mut $self, value: usize) {
            $self.write_u64(value as u64);
        }

        // The default method goes through `usize`, which loses the sign on a
        // 32-bit target.
        #[inline]
        fn write_isize(&mut $self, value: isize) {
            $self.write_i64(value as i64);
        }
    };
}
pub(crate) use hasher;

/// The block of a hasher between two calls, in the order of its bytes.
///
/// The bytes of a constant are stored at once, where two constant words would be
/// two stores, from which the instructions could not load a block without waiting.
pub(crate) type State = [u8; 16];

/// The state of a new hasher.
pub(crate) const START: State = {
    let (low, high) = LANE_START[0];
    (low as u128 | (high as u128) << 64).to_le_bytes()
};

/// A hasher that stays on one form of the round for a whole key.
struct Engine<A> {
    aes: A,
    state: State,
}

impl<A: Aes> Hasher for Engine<A> {
    hasher!(self, self.aes);
}

/// The block of two words.
#[inline(always)]
fn block<A: Aes>(aes: A, (low, high): Pair) -> A::Block {
    aes.block(low, high)
}

#[inline(always)]
fn load<A: Aes>(aes: A, bytes: &[u8; 16]) -> A::Block {
    block(aes, words(*bytes))
}

#[inline(always)]
fn store<A: Aes>(aes: A, block: A::Block) -> State {
    let (low, high) = aes.words(block);
    (u128::from(low) | u128::from(high) << 64).to_le_bytes()
}

/// One round over a state and an input, which is added first.
#[inline(always)]
fn absorbed<A: Aes>(aes: A, state: A::Block, input: A::Block, key: Pair) -> A::Block {
    aes.round(aes.xor(state, input), block(aes, key))
}

/// Two rounds. The high word of the last block is dropped.
#[inline(always)]
fn finished<A: Aes>(aes: A, state: A::Block) -> u64 {
    let once = aes.round(state, block(aes, FINAL_KEY[0]));
    aes.words(aes.round(once, block(aes, FINAL_KEY[1]))).0
}

/// The term that the length of a slice brings.
#[inline(always)]
const fn length_term(bytes: &[u8]) -> u64 {
    (bytes.len() as u64).wrapping_mul(LEN_M)
}

/// The state after a slice, which brings its length with it.
#[inline(always)]
fn try_write<A: Aes, E>(
    aes: A,
    state: A::Block,
    bytes: &[u8],
    progress: &mut (impl FnMut(u64) -> Result<(), E> + ?Sized),
) -> Result<A::Block, E> {
    let length = length_term(bytes);
    if bytes.len() <= 16 {
        progress(bytes.len() as u64)?;
        let (low, high) = pack(bytes);
        let input = aes.block(low ^ length, high);
        Ok(absorbed(aes, state, input, LANE_KEY[0]))
    } else if bytes.len() <= 32
        && let (Some(head), Some(tail)) = (bytes.first_chunk(), bytes.last_chunk())
    {
        progress(32)?;
        let head = aes.xor(load(aes, head), aes.block(length, 0));
        let state = absorbed(aes, state, head, LANE_KEY[0]);
        Ok(absorbed(aes, state, load(aes, tail), LANE_KEY[1]))
    } else {
        if APART {
            cold_path();
        }
        let (low, high) = aes.run(Compress { bytes, progress })?;
        let input = aes.block(low ^ length, high);
        Ok(absorbed(aes, state, input, LANE_KEY[0]))
    }
}

/// The keys of [`Compress`].
#[repr(align(16))]
struct LongKeys {
    start: [Pair; 4],
    lane: [Pair; 4],
    last: [Pair; 4],
    merge: [Pair; 2],
}

const LONG_KEYS: LongKeys = LongKeys {
    start: LANE_START,
    lane: LANE_KEY,
    last: FINAL_KEY,
    merge: MERGE_KEY,
};

/// Whether a long slice loads its keys through a pointer that the compiler cannot
/// see through.
///
/// Where the build states the instructions, a hash stands inline in the loop of its
/// caller, and the compiler would load the keys of a long slice before the loop and
/// again after each call in it, such as the comparison of a lookup.
const APART: bool = cfg!(all(target_arch = "x86_64", target_feature = "aes"));

/// Two words from a slice of over 32 bytes, on four lanes that do not wait for
/// each other. The caller mixes in the length, which the overlap of the parts
/// leaves open.
struct Compress<'a, P: ?Sized> {
    bytes: &'a [u8],
    progress: &'a mut P,
}

impl<E, P: FnMut(u64) -> Result<(), E> + ?Sized> Work for Compress<'_, P> {
    type Output = Result<Pair, E>;

    #[inline(always)]
    fn run<A: Aes>(self, aes: A) -> Result<Pair, E> {
        let Self { bytes, progress } = self;
        let own = LONG_KEYS;
        let keys = if APART { black_box(&LONG_KEYS) } else { &own };
        let mut lanes = keys.start.map(|start| block(aes, start));
        if let Some(last) = bytes.last_chunk::<64>() {
            // The last 64 bytes always make a step of their own. It overlaps the
            // one before where the length is no multiple of 64.
            for part in bytes[..bytes.len() - 1].as_chunks::<64>().0 {
                progress(64)?;
                step(aes, &keys.lane, &mut lanes, part);
            }
            progress(64)?;
            step(aes, &keys.lane, &mut lanes, last);
        } else {
            progress(64)?;
            step(aes, &keys.lane, &mut lanes, bytes);
        }
        for (lane, key) in lanes.iter_mut().zip(keys.last) {
            *lane = aes.round(*lane, block(aes, key));
        }
        let [a, b, c, d] = lanes;
        let left = absorbed(aes, a, b, keys.merge[0]);
        let right = absorbed(aes, c, d, keys.merge[1]);
        Ok(aes.words(aes.xor(left, right)))
    }
}

/// Takes the first and the last 32 of 33 to 64 bytes. They overlap below 64.
#[inline(always)]
fn step<A: Aes>(aes: A, keys: &[Pair; 4], lanes: &mut [A::Block; 4], part: &[u8]) {
    if let (Some(first), Some(last)) = (part.first_chunk::<32>(), part.last_chunk::<32>()) {
        let (first, last) = (first.as_chunks::<16>().0, last.as_chunks::<16>().0);
        let inputs = [&first[0], &first[1], &last[0], &last[1]];
        for ((lane, input), key) in lanes.iter_mut().zip(inputs).zip(*keys) {
            *lane = absorbed(aes, *lane, load(aes, input), key);
        }
    }
}

/// The hash of one value through its [`Hash`] implementation.
pub(crate) struct HashOne<T>(pub(crate) T);

impl<T: Hash> Work for HashOne<T> {
    type Output = u64;

    #[inline(always)]
    fn run<A: Aes>(self, aes: A) -> u64 {
        let mut engine = Engine { aes, state: START };
        self.0.hash(&mut engine);
        engine.finish()
    }
}

/// Takes one word into a state.
pub(crate) struct Word<'a>(pub(crate) &'a mut State, pub(crate) u64);

impl Work for Word<'_> {
    type Output = ();

    #[inline(always)]
    fn run<A: Aes>(self, aes: A) {
        let Self(state, word) = self;
        let next = absorbed(aes, load(aes, state), aes.block(word, 0), LANE_KEY[0]);
        *state = store(aes, next);
    }
}

/// Takes two words into a state.
pub(crate) struct Wide<'a>(pub(crate) &'a mut State, pub(crate) u128);

impl Work for Wide<'_> {
    type Output = ();

    #[inline(always)]
    fn run<A: Aes>(self, aes: A) {
        let Self(state, value) = self;
        let input = load(aes, &value.to_le_bytes());
        let next = absorbed(aes, load(aes, state), input, LANE_KEY[0]);
        *state = store(aes, next);
    }
}

/// Takes a slice into a state, unless `progress` refuses.
pub(crate) struct Write<'a, P: ?Sized> {
    pub(crate) state: &'a mut State,
    pub(crate) bytes: &'a [u8],
    pub(crate) progress: &'a mut P,
}

impl<E, P: FnMut(u64) -> Result<(), E> + ?Sized> Work for Write<'_, P> {
    type Output = Result<(), E>;

    #[inline(always)]
    fn run<A: Aes>(self, aes: A) -> Result<(), E> {
        let next = try_write(aes, load(aes, self.state), self.bytes, self.progress)?;
        *self.state = store(aes, next);
        Ok(())
    }
}

/// The hash of a state.
pub(crate) struct Finish<'a>(pub(crate) &'a State);

impl Work for Finish<'_> {
    type Output = u64;

    #[inline(always)]
    fn run<A: Aes>(self, aes: A) -> u64 {
        finished(aes, load(aes, self.0))
    }
}

/// The hash of a tagged slice of over 16 bytes that is the whole key.
pub(crate) struct Whole<'a, P: ?Sized> {
    pub(crate) tag: u8,
    pub(crate) bytes: &'a [u8],
    pub(crate) progress: &'a mut P,
}

impl<E, P: FnMut(u64) -> Result<(), E> + ?Sized> Work for Whole<'_, P> {
    type Output = Result<u64, E>;

    #[inline(always)]
    fn run<A: Aes>(self, aes: A) -> Result<u64, E> {
        let Self {
            tag,
            bytes,
            progress,
        } = self;
        let tag = u64::from(tag).wrapping_mul(K_A);
        if bytes.len() <= 32 {
            let (low, high) = LANE_START[0];
            let state = try_write(aes, aes.block(low ^ tag, high), bytes, progress)?;
            return Ok(finished(aes, state));
        }
        // Nothing follows the slice, so its two words meet the tag and the
        // length at once, in one fold.
        if APART {
            cold_path();
        }
        let (low, high) = aes.run(Compress { bytes, progress })?;
        let domain = SEED ^ FIN_X ^ tag ^ length_term(bytes);
        Ok(fold(low ^ high.rotate_left(29) ^ domain, FIN_M))
    }
}
