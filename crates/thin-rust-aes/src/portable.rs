// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The form of all three modes that every target runs: the cipher on bit planes and the
//! hash from integer products.

use thin_rust_block::{SecretArray, SecretBytes};

use crate::bitslice::Schedule;
use crate::field::{HashKey, ghash_key};
use crate::modes::{INPUT, NOTHING, OUTPUT, TOP, element, lengths, number, read, start, write};

/// The words of a plane in a pass over a long text. A word holds four blocks.
const LANES: usize = 4;
/// The bytes of such a pass.
const PASS: usize = 64 * LANES;

/// The numbers of the blocks of a pass. They are cleared, because key stream and keys
/// stand in them.
type Blocks<const LANES: usize> = SecretArray<[u128; 4], LANES>;

/// The state of one GCM key.
#[derive(Default)]
pub(crate) struct GcmKey {
    schedule: Schedule,
    hash_key: HashKey,
}

/// The state of one GCM-SIV key.
#[derive(Default)]
pub(crate) struct SivKey(Schedule);

pub(crate) fn gcm_new(key: &[u8; 32]) -> GcmKey {
    let mut made = GcmKey::default();
    made.schedule.expand(key);
    let mut blocks = Blocks::<1>::default();
    made.schedule.encrypt(&mut blocks);
    made.hash_key.prepare(ghash_key(blocks[0][0].swap_bytes()));
    made
}

pub(crate) fn siv_new(key: &[u8; 32]) -> SivKey {
    let mut made = SivKey::default();
    made.0.expand(key);
    made
}

/// Encrypts the buffer, or decrypts it where a tag came with it, and gives the tag of
/// the ciphertext.
pub(crate) fn gcm(
    key: &GcmKey,
    nonce: &[u8; 12],
    aad: &[u8],
    buffer: &mut [u8],
    received: Option<&[u8; 16]>,
) -> [u8; 16] {
    let GcmKey { schedule, hash_key } = key;
    // The counter 1 serves the tag, and the text starts at 2.
    let nonce = number(nonce);
    let mut mask = SecretArray::from_array([nonce | 1 << 120]);
    let counter = nonce | 2 << 120;
    let last = lengths::<false>(aad.len(), buffer.len());
    let hash = absorb::<false>(hash_key, 0, aad);
    let hash = if received.is_some() {
        crypt::<false, INPUT>(schedule, hash_key, hash, counter, buffer, &mut mask[0])
    } else {
        crypt::<false, OUTPUT>(schedule, hash_key, hash, counter, buffer, &mut mask[0])
    };
    (hash_key.dot(hash ^ last).swap_bytes() ^ mask[0]).to_le_bytes()
}

/// Encrypts the buffer, or decrypts it with the tag that came with it, and gives the
/// tag of the data and the plaintext.
pub(crate) fn siv(
    key: &SivKey,
    nonce: &[u8; 12],
    aad: &[u8],
    buffer: &mut [u8],
    received: Option<&[u8; 16]>,
) -> [u8; 16] {
    let nonce = number(nonce);
    let (mut schedule, mut hash_key) = (Schedule::default(), HashKey::default());
    derive(key, nonce, &mut schedule, &mut hash_key);
    let last = lengths::<true>(aad.len(), buffer.len());
    let hash = absorb::<true>(&hash_key, 0, aad);
    let mut unused = 0;
    let hash = if let Some(received) = received {
        let counter = u128::from_le_bytes(*received) | TOP;
        crypt::<true, OUTPUT>(&schedule, &hash_key, hash, counter, buffer, &mut unused)
    } else {
        absorb::<true>(&hash_key, hash, buffer)
    };
    let mut tag = [[0; 4]];
    tag[0][0] = (hash_key.dot(hash ^ last) ^ nonce) & !TOP;
    schedule.encrypt(&mut tag);
    let tag = tag[0][0];
    if received.is_none() {
        let counter = tag | TOP;
        crypt::<true, NOTHING>(&schedule, &hash_key, hash, counter, buffer, &mut unused);
    }
    tag.to_le_bytes()
}

/// The keys of one nonce, RFC 8452, section 4.
fn derive(key: &SivKey, nonce: u128, schedule: &mut Schedule, hash_key: &mut HashKey) {
    const HALF: u128 = u64::MAX as u128;
    let mut parts = Blocks::<2>::default();
    for (counter, part) in (0..).zip(parts.as_flattened_mut()) {
        *part = nonce << 32 | counter;
    }
    key.0.encrypt(&mut parts);
    let parts = parts.as_flattened();
    let mut bytes = SecretBytes::<32>::new();
    for (to, pair) in bytes
        .as_chunks_mut::<16>()
        .0
        .iter_mut()
        .zip([&parts[2..], &parts[4..]])
    {
        *to = (pair[0] & HALF | pair[1] << 64).to_le_bytes();
    }
    schedule.expand(&bytes);
    hash_key.prepare(parts[0] & HALF | parts[1] << 64);
}

fn absorb<const SIV: bool>(hash_key: &HashKey, hash: u128, data: &[u8]) -> u128 {
    let (blocks, rest) = data.as_chunks::<16>();
    let step = |hash, block| hash_key.dot(hash ^ element::<SIV>(block));
    let hash = blocks
        .iter()
        .fold(hash, |hash, block| step(hash, u128::from_le_bytes(*block)));
    if rest.is_empty() {
        hash
    } else {
        step(hash, read(rest))
    }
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

/// Counter mode on the buffer, and the hash after the text. GCM gets `mask` encrypted
/// beside the end of the text.
fn crypt<const SIV: bool, const HASH: u8>(
    schedule: &Schedule,
    hash_key: &HashKey,
    mut hash: u128,
    mut counter: u128,
    buffer: &mut [u8],
    mask: &mut u128,
) -> u128 {
    let mut work = |part: &mut [u8], add_stream: &mut dyn FnMut(&mut u128, &mut [u8])| {
        if HASH == INPUT {
            hash = absorb::<SIV>(hash_key, hash, part);
        }
        add_stream(&mut counter, part);
        if HASH == OUTPUT {
            hash = absorb::<SIV>(hash_key, hash, part);
        }
    };
    let (passes, rest) = buffer.as_chunks_mut::<PASS>();
    for pass in passes {
        work(pass, &mut |counter, part| {
            add_stream::<SIV, LANES>(schedule, counter, part, None);
        });
    }
    // The last place of a pass is for the mask, so a pass of its own is needed only
    // where text fills it.
    let whole = rest.len().saturating_sub(48).div_ceil(64) * 64;
    let (parts, end) = rest.split_at_mut(whole.min(rest.len()));
    for part in parts.chunks_mut(64) {
        work(part, &mut |counter, part| {
            add_stream::<SIV, 1>(schedule, counter, part, None);
        });
    }
    if !SIV || !end.is_empty() {
        work(end, &mut |counter, part| {
            add_stream::<SIV, 1>(schedule, counter, part, Some(&mut *mask));
        });
    }
    hash
}

/// Adds the key stream to at most `4 LANES` blocks and moves the counter on by that
/// number. A mask takes the last of these places and is encrypted there.
fn add_stream<const SIV: bool, const LANES: usize>(
    schedule: &Schedule,
    counter: &mut u128,
    part: &mut [u8],
    mask: Option<&mut u128>,
) {
    let mut stream = Blocks::<LANES>::default();
    for block in stream.as_flattened_mut() {
        *block = *counter;
        *counter = advance::<SIV>(*counter);
    }
    if let Some(mask) = &mask {
        stream[LANES - 1][3] = **mask;
    }
    schedule.encrypt(&mut stream);
    if let Some(mask) = mask {
        *mask = stream[LANES - 1][3];
    }
    for (block, stream) in part.chunks_mut(16).zip(stream.as_flattened()) {
        if let Some(block) = block.as_mut_array::<16>() {
            *block = (u128::from_le_bytes(*block) ^ stream).to_le_bytes();
        } else {
            let sum = start(read(block) ^ stream, block.len());
            write(sum, block);
        }
    }
}

/// One forward schedule serves both directions.
pub(crate) type CbcKey = Schedule;

pub(crate) fn cbc_new(key: &[u8; 32]) -> CbcKey {
    let mut schedule = Schedule::default();
    schedule.expand(key);
    schedule
}

/// Decryption can work on independent blocks. Encryption needs the previous
/// result before it can start the next block.
pub(crate) fn cbc(schedule: &CbcKey, iv: &[u8; 16], blocks: &mut [[u8; 16]], decrypt: bool) {
    let mut previous = u128::from_le_bytes(*iv);
    if decrypt {
        let (passes, rest) = blocks.as_chunks_mut::<16>();
        for pass in passes {
            decrypt_pass::<LANES>(schedule, &mut previous, pass);
        }
        for part in rest.chunks_mut(4) {
            decrypt_pass::<1>(schedule, &mut previous, part);
        }
    } else {
        let mut work = Blocks::<1>::default();
        for block in blocks {
            work[0][0] = u128::from_le_bytes(*block) ^ previous;
            schedule.encrypt(&mut work);
            previous = work[0][0];
            *block = previous.to_le_bytes();
        }
    }
}

fn decrypt_pass<const LANES: usize>(
    schedule: &Schedule,
    previous: &mut u128,
    blocks: &mut [[u8; 16]],
) {
    let mut work = Blocks::<LANES>::default();
    for (state, block) in work.as_flattened_mut().iter_mut().zip(blocks.iter()) {
        *state = u128::from_le_bytes(*block);
    }
    schedule.decrypt(&mut work);
    for (state, block) in work.as_flattened().iter().zip(blocks) {
        let next = u128::from_le_bytes(*block);
        *block = (state ^ *previous).to_le_bytes();
        *previous = next;
    }
}
