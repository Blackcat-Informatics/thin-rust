// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Frozen values of the hasher.
//!
//! They are answers of the source of this crate before it moved here. A change
//! of any of them is a change of the function. They prove no quality, which
//! `distribution.rs` measures.

#![forbid(unsafe_code)]

mod support;

use core::hash::Hasher;

use support::one;
use thin_rust_fixed_hash::FixedHasher;
use thin_rust_testkit::rng::xoshiro256_bytes;
use thin_rust_testkit::vectors::answer_digest;

#[test]
fn integers_give_the_frozen_values() {
    assert_eq!(one(|_| {}), 0x4d24_2168_e993_2ffa);
    for (word, hash) in [
        (0, 0x38a3_8d65_3c1e_201b),
        (1, 0x563f_9d7e_73f4_1365),
        (0xff, 0x8136_c505_69e1_4275),
        (0xffff_ffff, 0x191c_e4b5_fea8_b8ca),
        (u64::MAX, 0x2c40_ed65_8686_0b12),
    ] {
        assert_eq!(one(|h| h.write_u64(word)), hash, "{word:#x}");
    }
    for (word, hash) in [
        (0, 0x03e5_a157_08c4_f0b5),
        (1, 0xecab_fad8_db5f_2e35),
        (0xffff_ffff, 0xaaff_c6cd_230f_c1cc),
        (u128::MAX, 0x98b5_2472_77b4_a4b8),
    ] {
        assert_eq!(one(|h| h.write_u128(word)), hash, "{word:#x}");
    }
}

/// The seed of the bytes for one length of the sweep below.
fn seed(length: usize, salt: u64) -> u64 {
    0x7075_7272_6466_0000 | (length as u64) << 1 | salt
}

/// Each side of every length at which the packing or the schedule changes.
#[test]
fn slices_give_the_frozen_values() {
    for (length, written, terminal) in [
        (0, 0xde04_a009_2fde_fff7, 0xe6c3_114e_4020_b9cd),
        (1, 0x2f5c_0064_931d_ede5, 0x12a2_9f32_04f4_b46f),
        (3, 0x1b7e_6f3e_af2b_8016, 0x0dc0_c8ca_c976_94d1),
        (4, 0x8d23_6b18_4f1e_4e25, 0x6b8c_4005_8677_0ee0),
        (8, 0x898e_0818_36af_ec34, 0x0ad8_54d7_2fd7_f89a),
        (9, 0x8a0a_9384_1db3_bc0d, 0x9e09_b91e_2cd6_15a3),
        (16, 0xc0bd_fc92_b1f2_d741, 0x1e12_6b9e_687d_4358),
        (17, 0xdb13_8377_0731_460d, 0x0da4_8623_becd_d0a6),
        (32, 0x382f_f9b2_800c_5e13, 0x63cb_9896_bfc7_2f91),
        (33, 0x7fdd_69c1_7112_73be, 0x6a2a_19ce_6369_e2f0),
        (64, 0x47dc_0009_07d8_168a, 0x53ff_3704_e690_4697),
        (65, 0x0629_1b8b_0bbe_e09d, 0xdd20_b40b_b961_777e),
        (300, 0xe50a_e8c9_ffc5_8785, 0x82c0_1cd4_8649_c19e),
    ] {
        let bytes = xoshiro256_bytes(length, seed(length, 0));
        assert_eq!(one(|h| h.write(&bytes)), written, "{length} bytes");
        let whole = FixedHasher::hash_terminal(3, &bytes);
        assert_eq!(whole, terminal, "{length} bytes");
    }
}

/// The state carries from one field to the next.
#[test]
fn a_chain_of_fields_gives_the_frozen_value() {
    let bytes = xoshiro256_bytes(67, 0x311f_105d_5c34_a60e);
    let hash = one(|h| {
        h.write_u32(0x3fa4_8aaf);
        h.write(&bytes);
        h.write_u8(0xa2);
        h.write_u64(0xfd96_e35d_f981_2408);
    });
    assert_eq!(hash, 0xf0b9_8b32_b68b_4026);
}

/// Every length from 0 to 300, with two inputs for each.
#[test]
fn every_short_length_gives_the_frozen_values() {
    let mut answers = Vec::new();
    for length in 0..=300 {
        for salt in 0..2 {
            let bytes = xoshiro256_bytes(length, seed(length, salt));
            answers.push(one(|h| h.write(&bytes)));
            answers.extend([0, 3].map(|tag| FixedHasher::hash_terminal(tag, &bytes)));
        }
    }
    assert_eq!(answers.len(), 1806);
    assert_eq!(
        answer_digest(answers.iter().map(|hash| format!("{hash:016x}"))),
        "103c95dbd05cd87f38420e8120a3587c85dc4a3cbd4dd92cadceb199b6f13b8d"
    );
}
