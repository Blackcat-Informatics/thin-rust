// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Count words in a map without a random seed, find the same hashes on every
//! target, and stop the hash of a long key at a limit of work.

#![forbid(unsafe_code)]

use std::collections::HashMap;
use std::hash::Hasher;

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
    assert_eq!(hash_one(&1_u64), 0x563f_9d7e_73f4_1365);
    assert_eq!(hash_one(&u128::MAX), 0x98b5_2472_77b4_a4b8);
    let mut key = [0; 100];
    for (byte, value) in key.iter_mut().zip(0..) {
        *byte = value;
    }
    for (len, hash) in [
        (3, 0x7ec3_77ae_287f_a584),
        (8, 0xf13d_e376_85cc_16e3),
        (16, 0xd33d_a98f_ced0_e152),
        (32, 0x9fc6_8fc5_d3e2_f925),
        (100, 0x9685_08e8_264f_de0d),
    ] {
        assert_eq!(FixedHasher::hash_terminal(1, &key[..len]), hash);
    }
    assert_eq!(pack_short_bytes(&key[..9]), 0x08_0706_0504_0302_0100);

    // A caller that pays for each block refuses the third one, and the hasher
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
