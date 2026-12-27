// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Count words in a map without a random seed, find the same hashes on every
//! target, and stop the hash of a long key at a limit of work.

#![forbid(unsafe_code)]

use std::collections::HashMap;
use std::hash::{Hash, Hasher};

use thin_rust_fixed_hash::{FixedHasher, FixedState, hash_one, pack_short_bytes};

fn main() {
    let mut counts: HashMap<&str, u32, FixedState> = HashMap::default();
    for word in "the cat and the dog and the bird".split(' ') {
        *counts.entry(word).or_default() += 1;
    }
    assert_eq!(counts["the"], 3);
    assert_eq!(counts["and"], 2);
    assert_eq!(counts.len(), 5);

    // One value for each way that a key is taken, the same on every target.
    assert_eq!(hash_one(&1_u64), 0x0317_b726_10c3_9957);
    assert_eq!(hash_one(&u128::MAX), 0x3ce4_725f_6f89_b744);
    // A negative `isize` keeps its sign where it has 32 bits.
    assert_eq!(hash_one(&-1_i64), 0x7dcc_0a7d_d765_062a);
    assert_eq!(hash_one(&-1_isize), 0x7dcc_0a7d_d765_062a);
    let mut driven = FixedHasher::default();
    (-1_isize).hash(&mut driven);
    assert_eq!(driven.finish(), 0x7dcc_0a7d_d765_062a);
    let mut key = [0; 100];
    for (byte, value) in key.iter_mut().zip(0..) {
        *byte = value;
    }
    for (len, hash) in [
        (3, 0x7ec3_77ae_287f_a584),
        (8, 0xf13d_e376_85cc_16e3),
        (16, 0xd33d_a98f_ced0_e152),
        (32, 0x2720_77f4_a4f8_c0ea),
        (100, 0x949b_e752_1466_3be7),
    ] {
        assert_eq!(FixedHasher::hash_terminal(1, &key[..len]), hash);
    }
    assert_eq!(pack_short_bytes(&key[..9]), 0x08_0706_0504_0302_0100);

    // A caller that pays for each block refuses the second one, and the hasher
    // stays as it was.
    let mut hasher = FixedHasher::default();
    let before = hasher.finish();
    let mut budget = 64;
    let refused = hasher.try_write(&key, &mut |bytes| {
        budget = u64::checked_sub(budget, bytes).ok_or("over the budget")?;
        Ok(())
    });
    assert_eq!(refused, Err("over the budget"));
    assert_eq!(hasher.finish(), before);
}
