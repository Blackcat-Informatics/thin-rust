// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The bytes of both preimages, which stored values depend on.
//!
//! The digests are those that the multiset module of `PurRDF` gives at the
//! revision that the inventory of this crate names. That module fixes BLAKE3
//! as its digest function and frames the two domains below in its own tests,
//! so this file does the same. The crate itself has neither.

#![forbid(unsafe_code)]

use thin_rust_frame::Domain;
use thin_rust_hex::encode;
use thin_rust_multiset::{Multiset256, sorted_preimage_with};

const ROWS: Domain = Domain::new(b"purrdf-hash/test/rows");
const OTHER: Domain = Domain::new(b"purrdf-hash/test/other");

/// BLAKE3 of a message of one chunk, which is at most 1,024 bytes, written
/// from sections 2.1 to 2.6 of the BLAKE3 specification.
fn blake3(message: &[u8]) -> [u8; 32] {
    const START: u32 = 1;
    const END: u32 = 2;
    const ROOT: u32 = 8;
    const IV: [u32; 8] = [
        0x6a09_e667,
        0xbb67_ae85,
        0x3c6e_f372,
        0xa54f_f53a,
        0x510e_527f,
        0x9b05_688c,
        0x1f83_d9ab,
        0x5be0_cd19,
    ];
    const PERMUTATION: [usize; 16] = [2, 6, 3, 10, 7, 0, 4, 13, 1, 11, 12, 5, 9, 14, 15, 8];
    /// The columns and then the diagonals of the state.
    const QUARTERS: [[usize; 4]; 8] = [
        [0, 4, 8, 12],
        [1, 5, 9, 13],
        [2, 6, 10, 14],
        [3, 7, 11, 15],
        [0, 5, 10, 15],
        [1, 6, 11, 12],
        [2, 7, 8, 13],
        [3, 4, 9, 14],
    ];
    assert!(message.len() <= 1024, "the message has more than one chunk");
    let count = message.len().div_ceil(64).max(1);
    let mut chain = IV;
    for at in 0..count {
        let part = &message[64 * at..message.len().min(64 * at + 64)];
        let mut block = [0; 64];
        block[..part.len()].copy_from_slice(part);
        let mut words = [0; 16];
        for (word, bytes) in words.iter_mut().zip(block.as_chunks::<4>().0) {
            *word = u32::from_le_bytes(*bytes);
        }
        let mut flags = 0;
        if at == 0 {
            flags |= START;
        }
        if at + 1 == count {
            flags |= END | ROOT;
        }
        let mut state = [0; 16];
        state[..8].copy_from_slice(&chain);
        state[8..12].copy_from_slice(&IV[..4]);
        state[14] = part.iter().map(|_| 1).sum();
        state[15] = flags;
        for _ in 0..7 {
            for ([a, b, c, d], pair) in QUARTERS.into_iter().zip(words.as_chunks::<2>().0) {
                for (word, [right, left]) in pair.iter().zip([[16, 12], [8, 7]]) {
                    state[a] = state[a].wrapping_add(state[b]).wrapping_add(*word);
                    state[d] = (state[d] ^ state[a]).rotate_right(right);
                    state[c] = state[c].wrapping_add(state[d]);
                    state[b] = (state[b] ^ state[c]).rotate_right(left);
                }
            }
            words = PERMUTATION.map(|from| words[from]);
        }
        for (word, place) in chain.iter_mut().zip(0..) {
            *word = state[place] ^ state[place + 8];
        }
    }
    let mut digest = [0; 32];
    for (bytes, word) in digest.as_chunks_mut::<4>().0.iter_mut().zip(chain) {
        *bytes = word.to_le_bytes();
    }
    digest
}

/// The member of a seed: 32 bytes that count up from 31 times the seed.
fn member(seed: u8) -> [u8; 32] {
    let mut bytes = [0; 32];
    for (byte, step) in bytes.iter_mut().zip(0..) {
        *byte = seed.wrapping_mul(31).wrapping_add(step);
    }
    bytes
}

fn accounting(domain: Domain, set: &Multiset256) -> Vec<u8> {
    let mut bytes = Vec::new();
    set.accounting_preimage_with(domain, &mut |part| bytes.extend_from_slice(part));
    assert_eq!(
        thin_rust_multiset::accounting_preimage_len(domain),
        Some(bytes.len())
    );
    let mut prefix = Vec::new();
    let result = set.try_accounting_preimage_with(domain, |part| {
        if prefix.len() == 8 {
            return Err("domain refused");
        }
        prefix.extend_from_slice(part);
        Ok(())
    });
    assert_eq!(result, Err("domain refused"));
    assert_eq!(prefix, bytes[..8]);
    bytes
}

fn sorted(domain: Domain, seeds: &[u8]) -> Vec<u8> {
    let mut members: Vec<_> = seeds.iter().map(|&seed| member(seed)).collect();
    members.sort_unstable();
    let mut bytes = Vec::new();
    sorted_preimage_with(domain, members, &mut |part| bytes.extend_from_slice(part));
    assert_eq!(
        thin_rust_multiset::sorted_preimage_len(domain, seeds.len()),
        Some(bytes.len())
    );
    bytes
}

/// Each row: the domain, the seeds of the members, the sum, and the BLAKE3
/// digests of the accounting preimage and the sorted preimage.
#[test]
fn the_values_of_the_donor_stay() {
    let rows: [(Domain, &[u8], &str, &str, &str); 6] = [
        (
            ROWS,
            &[],
            "0000000000000000000000000000000000000000000000000000000000000000",
            "1a9343ced7155159c356a6ce1fa3bee2ab6418ae515da2f894df28a447da8083",
            "4dba9e3c3fa980a6db16690e0685ab983fc28d6ec6514842d0c9a684a5ebd646",
        ),
        (
            ROWS,
            &[1],
            "1f202122232425262728292a2b2c2d2e2f303132333435363738393a3b3c3d3e",
            "8f310916adf9ec397eb04c3e0d496203097df4dc4872c1e7c39c96f08df260ba",
            "dbd19f73e0332a005a7c179ed44486384c2e7d84f3a897e74faaeed61e81b26c",
        ),
        (
            ROWS,
            &[1, 1, 1],
            "5d606366696c6f7275787b7e8184878a8d909396999c9fa2a5a8abaeb1b4b7ba",
            "9c71e4c0da4f943e596a0a1459aa6fb2a0a66e1594714e436d8c55071bb215e5",
            "a30f592dbc6b882a6d446fbbc8a071d31ea1be1ee03c8fae3a28ac0346f950a5",
        ),
        (
            ROWS,
            &[1, 2],
            "5d5f61636567696b6d6f71737577797b7d7f81838587898b8d8f91939597999b",
            "2582113491bd5831fc9cd770b8273cb0bd68f79421e812e4cbb1b5a04a192ca0",
            "810e24ac6c02573db22bb1531b515a06a1fbd4b2a008811367b560b3330325ca",
        ),
        (
            ROWS,
            &[9, 1, 9],
            "4d505356595c5f6265686b6e7174777a7d808386898c8f9295989b9ea1a4a7aa",
            "974ff2ef98a8bfb2190a2d0c63af6502edf6916297dd4b8abce802b7d023c450",
            "83988daabb42d8c42b03e37da850552beef9892078db98da3e59025c43ba1d2d",
        ),
        (
            OTHER,
            &[1, 2],
            "5d5f61636567696b6d6f71737577797b7d7f81838587898b8d8f91939597999b",
            "30548d9cc79c7187ad9797c6f4f96e239018e11d632fe81418fa0e98682b72ae",
            "07e7822a03a031ed9fc704c36178f2aa89298a3d0550d353dff74f363e196060",
        ),
    ];
    for (domain, seeds, sum, check, identity) in rows {
        let mut set = Multiset256::default();
        for &seed in seeds {
            set.insert(member(seed)).expect("few members");
        }
        assert_eq!(encode(set.sum()), sum, "the sum of {seeds:?}");
        assert_eq!(
            encode(&blake3(&accounting(domain, &set))),
            check,
            "{seeds:?}"
        );
        assert_eq!(
            encode(&blake3(&sorted(domain, seeds))),
            identity,
            "{seeds:?}"
        );
    }
}

/// The layouts of the documentation, with every byte written out.
#[test]
fn the_preimages_have_the_stated_layout() {
    const SHORT: Domain = Domain::new(b"d/1");
    let set = Multiset256::from_parts(member(2), 0x0102);
    let mut expected = b"\x03\0\0\0\0\0\0\0d/1".to_vec();
    expected.extend_from_slice(&[2, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    expected.extend_from_slice(&member(2));
    assert_eq!(accounting(SHORT, &set), expected);

    let mut expected = b"\x03\0\0\0\0\0\0\0d/1".to_vec();
    expected.extend_from_slice(&member(1));
    expected.extend_from_slice(&member(2));
    expected.extend_from_slice(&member(2));
    expected.extend_from_slice(&[3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(sorted(SHORT, &[2, 1, 2]), expected);
}
