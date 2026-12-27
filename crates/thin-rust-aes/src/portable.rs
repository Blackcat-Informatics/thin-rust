// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The form of both modes that every target runs: the cipher on bit planes and the
//! hash from integer products.

use core::array::from_fn;

use crate::bitslice::Schedule;
use crate::field::HashKey as Powers;
use crate::modes::{INPUT, OUTPUT, element, modes};

/// The words of a plane in a pass over a long text. A word holds four blocks.
const LANES: usize = 4;
/// The bytes of such a pass.
const PASS: usize = 64 * LANES;

modes!();

fn expand(key: &[u8; 32]) -> Schedule {
    Schedule::new(key)
}

/// This form needs the first power alone.
fn prepare(key: u128, _blocks: usize) -> Powers {
    Powers::new(key)
}

fn encrypt<const N: usize>(schedule: &Schedule, blocks: [u128; N]) -> [u128; N] {
    const { assert!(N <= 8) };
    let mut lanes = [[0; 4]; 2];
    lanes.as_flattened_mut()[..N].copy_from_slice(&blocks);
    if N <= 4 {
        schedule.encrypt::<1>(&mut lanes.as_chunks_mut().0[0]);
    } else {
        schedule.encrypt::<2>(&mut lanes);
    }
    from_fn(|i| lanes.as_flattened()[i])
}

fn absorb<const SIV: bool>(powers: &Powers, hash: u128, data: &[u8]) -> u128 {
    let (blocks, rest) = data.as_chunks::<16>();
    let step =
        |hash, block: &[u8; 16]| powers.dot(hash ^ element::<SIV>(u128::from_le_bytes(*block)));
    let hash = blocks.iter().fold(hash, step);
    if rest.is_empty() {
        return hash;
    }
    let mut last = [0; 16];
    last[..rest.len()].copy_from_slice(rest);
    step(hash, &last)
}

/// The counter block after `counter`.
#[inline]
fn advance<const SIV: bool>(counter: u128) -> u128 {
    const FIELD: u128 = 0xffff_ffff;
    let shift = if SIV { 0 } else { 96 };
    #[expect(clippy::cast_possible_truncation, reason = "the counter has 32 bits")]
    let number = (counter >> shift) as u32;
    let next = if SIV {
        number.wrapping_add(1)
    } else {
        number.swap_bytes().wrapping_add(1).swap_bytes()
    };
    counter & !(FIELD << shift) | u128::from(next) << shift
}

fn crypt<const SIV: bool, const HASH: u8>(
    schedule: &Schedule,
    powers: &Powers,
    mut hash: u128,
    mut counter: u128,
    buffer: &mut [u8],
) -> u128 {
    let mut work = |part: &mut [u8], add_stream: fn(&Schedule, &mut u128, &mut [u8])| {
        if HASH == INPUT {
            hash = absorb::<SIV>(powers, hash, part);
        }
        add_stream(schedule, &mut counter, part);
        if HASH == OUTPUT {
            hash = absorb::<SIV>(powers, hash, part);
        }
    };
    let (passes, rest) = buffer.as_chunks_mut::<PASS>();
    for pass in passes {
        work(pass, add_stream::<SIV, LANES>);
    }
    for part in rest.chunks_mut(64) {
        work(part, add_stream::<SIV, 1>);
    }
    hash
}

/// Adds the key stream to at most `4 LANES` blocks and moves the counter on by that
/// number.
fn add_stream<const SIV: bool, const LANES: usize>(
    schedule: &Schedule,
    counter: &mut u128,
    part: &mut [u8],
) {
    let mut stream = [[0; 4]; LANES];
    for block in stream.as_flattened_mut() {
        *block = *counter;
        *counter = advance::<SIV>(*counter);
    }
    schedule.encrypt(&mut stream);
    for (block, stream) in part.chunks_mut(16).zip(stream.as_flattened()) {
        if let Some(block) = block.as_mut_array::<16>() {
            *block = (u128::from_le_bytes(*block) ^ stream).to_le_bytes();
        } else {
            for (byte, stream) in block.iter_mut().zip(stream.to_le_bytes()) {
                *byte ^= stream;
            }
        }
    }
}
