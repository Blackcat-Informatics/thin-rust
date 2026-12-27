// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! `XXH64` gives the answers of the reference library, at once, in every
//! split and at every alignment.
//!
//! The expected values have two sources, and both give values alone. The
//! authors of the specification publish a table of answers in the file
//! `tests/sanity_test_vectors.h` of the xxHash repository, from which
//! [`PUBLISHED`] takes some. The others are answers of the function `XXH64` of
//! libxxhash 0.8.4, the authors' reference library, taken by calling the
//! installed library with the inputs below. The specification itself states no
//! test values.

#![forbid(unsafe_code)]

use std::hash::Hasher;

use thin_rust_xxh64::{PRIME_1, Xxh64, hash, hash_parts};

/// The seeds of the table that the authors publish.
const PUBLISHED_SEEDS: [u64; 2] = [0, 0x9e37_79b1];

/// Lengths of [`published_input`] with the published answer under each of
/// [`PUBLISHED_SEEDS`].
const PUBLISHED: [(usize, [u64; 2]); 8] = [
    (0, [0xef46_db37_51d8_e999, 0xac75_fda2_929b_17ef]),
    (1, [0xe934_a84a_db05_2768, 0x5014_6076_43a9_b4c3]),
    (8, [0xcdbc_f538_e71d_1348, 0xfe0c_047a_5353_cdac]),
    (14, [0x8282_dcc4_994e_35c8, 0xc3bd_6bf6_3deb_6df0]),
    (32, [0x18b2_1649_2bb4_4b70, 0xb3f3_3bdf_93ad_e409]),
    (101, [0xa51e_a210_1b2d_114c, 0x6b38_a5bb_ba1f_049c]),
    (222, [0xb641_ae8c_b691_c174, 0x20cb_8ab7_ae10_c14a]),
    (4160, [0xeee6_a4e2_ac95_2a5e, 0xa4cb_59e1_9d6a_35f9]),
];

/// Zero, one, the seed that makes the fourth accumulator zero, and the largest
/// one.
const SEEDS: [u64; 4] = [0, 1, PRIME_1, u64::MAX];

/// The first bytes of the input with their answers under each seed: around each
/// word of the tail, and around one, two and many stripes.
const ANSWERS: [(usize, [u64; 4]); 21] = [
    (
        0,
        [
            0xef46_db37_51d8_e999,
            0xd5af_ba13_36a3_be4b,
            0x6ec6_d05f_61c7_e7a7,
            0x298f_4c84_b24f_5380,
        ],
    ),
    (
        1,
        [
            0xe934_a84a_db05_2768,
            0x7719_17c7_f6ee_2451,
            0x6050_8b0c_ed72_c717,
            0x8ba3_3288_05e3_7c90,
        ],
    ),
    (
        3,
        [
            0xa9cf_36b4_1f9e_7d09,
            0x5b73_4683_4938_bf40,
            0xe48f_87d9_b241_0b5e,
            0xac5c_50e8_2920_3f94,
        ],
    ),
    (
        4,
        [
            0x435f_59a3_3b7e_b3d1,
            0x15bb_bd2c_6369_4c59,
            0x845c_53e4_cac7_ca2c,
            0x7211_b22f_27bb_fa2b,
        ],
    ),
    (
        5,
        [
            0x75ef_30ae_ac84_70ba,
            0xdd7d_307e_4dbc_7c7a,
            0x66eb_9139_c66e_fff7,
            0x299d_848e_5019_687e,
        ],
    ),
    (
        7,
        [
            0x651c_1bb8_102d_53ea,
            0xea05_0f15_ab25_4eb8,
            0x9fb0_8a0d_9029_5b5f,
            0xd9a3_f6d7_9684_b6ca,
        ],
    ),
    (
        8,
        [
            0x538c_ac3b_18f9_ef8e,
            0xba59_e0c9_8f23_1c5c,
            0x9ff4_e541_b4cb_78ee,
            0xe1d4_917c_eb78_e40a,
        ],
    ),
    (
        9,
        [
            0x8205_bfaa_3589_d37e,
            0xf474_6426_53b1_eceb,
            0xe718_0588_87e7_b8fa,
            0xff56_3dc1_24d2_746e,
        ],
    ),
    (
        12,
        [
            0x52b6_afe4_26c6_92ff,
            0x51a6_ef29_4430_0ee9,
            0x7292_5df4_6f99_cfd5,
            0x9295_6e1f_9979_89dd,
        ],
    ),
    (
        15,
        [
            0x2411_84d4_482f_f811,
            0x05d8_d859_a881_5481,
            0x15b5_0db3_d7c4_ad5e,
            0x9f53_ab84_7ad6_6889,
        ],
    ),
    (
        16,
        [
            0x2b72_a043_e551_fe02,
            0xfa7a_e794_426d_cf58,
            0x8498_82af_47ab_20d1,
            0x7d17_992c_9b00_9b63,
        ],
    ),
    (
        24,
        [
            0x4be3_a227_2f7f_c772,
            0x548d_f347_68cc_767a,
            0x7d33_25c8_12c6_7537,
            0xd64c_32bb_438f_7048,
        ],
    ),
    (
        28,
        [
            0xcea5_35eb_c707_6314,
            0x9c13_67b8_842b_04d8,
            0x61c4_fc8c_996b_2f1f,
            0x3dc2_4ac4_a056_d14a,
        ],
    ),
    (
        31,
        [
            0x4071_dd13_10fa_5da9,
            0x12c3_d571_2313_0b53,
            0x97bd_2679_7aca_67cc,
            0x9e56_ada5_bb89_24f2,
        ],
    ),
    (
        32,
        [
            0x13ee_8a64_346f_0691,
            0xca07_bbfc_2578_eab4,
            0xbcfe_ebe4_f889_259d,
            0xdac8_c642_8d12_63c5,
        ],
    ),
    (
        33,
        [
            0xf756_1949_9e2e_2e99,
            0x215b_048b_2bb8_34ba,
            0x86ed_0765_da4d_cc8d,
            0xbb56_c346_80d7_1d8f,
        ],
    ),
    (
        63,
        [
            0x63a8_9bd4_f10c_9d1e,
            0x49cc_fa06_622b_d6f3,
            0x91c2_aa8e_6263_c518,
            0x183d_b9cd_1cae_c222,
        ],
    ),
    (
        64,
        [
            0xfb24_d94d_e825_912f,
            0x77cd_6553_2261_872c,
            0x2c73_b04e_510d_a464,
            0x2951_4adc_0bcd_3595,
        ],
    ),
    (
        65,
        [
            0xb853_7309_01e1_daee,
            0xb2aa_b985_a22b_d29d,
            0x829b_e70d_8946_e1a6,
            0xa0c7_d96c_5d5e_6245,
        ],
    ),
    (
        100,
        [
            0x8a5b_7a72_e578_e053,
            0xf93c_de6c_28ed_6580,
            0xa5a7_039b_5540_17a6,
            0x494c_4f98_515a_5f2d,
        ],
    ),
    (
        1024,
        [
            0xe27e_39a2_8e1b_5640,
            0x4e19_e9f3_53b5_f676,
            0x2866_10dd_bdd6_7606,
            0x73b0_495a_b8d3_aac1,
        ],
    ),
];

/// Under each seed, the answers for every length from 0 to 256 as
/// little-endian bytes, one after the other, hashed with the seed zero.
const EVERY_LENGTH: [u64; 4] = [
    0x20e6_cc37_8709_5cea,
    0x271b_44dd_4ad8_157d,
    0xb2ba_66c7_a41b_0c94,
    0xc576_031a_c477_2cb4,
];

/// Byte `i` is the top byte of `i` times an odd constant modulo 2^32, so no
/// two lanes of a stripe are equal.
fn input() -> Vec<u8> {
    (0..1024_u32)
        .map(|index| index.wrapping_mul(0x9e37_79b1).to_be_bytes()[0])
        .collect()
}

/// The input of the published table: each byte is the top byte of a word that
/// starts as the second seed and is multiplied by one constant for the next.
/// The constant is not [`PRIME_1`], from which it differs in the last digit.
fn published_input() -> Vec<u8> {
    std::iter::successors(Some(PUBLISHED_SEEDS[1]), |word| {
        Some(word.wrapping_mul(0x9e37_79b1_85eb_ca8d))
    })
    .take(4160)
    .map(|word| word.to_be_bytes()[0])
    .collect()
}

#[test]
fn the_published_answers_are_given() {
    let input = published_input();
    for (length, answers) in PUBLISHED {
        for (seed, answer) in PUBLISHED_SEEDS.into_iter().zip(answers) {
            assert_eq!(
                hash(seed, &input[..length]),
                answer,
                "{length} bytes, seed {seed:#x}"
            );
        }
    }
}

#[test]
fn short_texts_have_the_reference_answers() {
    assert_eq!(hash(0, b""), 0xef46_db37_51d8_e999);
    assert_eq!(hash(0, b"a"), 0xd24e_c4f1_a98c_6e5b);
    assert_eq!(hash(0, b"abc"), 0x44bc_2cf5_ad77_0999);
}

#[test]
fn every_boundary_and_seed_has_the_reference_answer() {
    let input = input();
    for (length, answers) in ANSWERS {
        for (seed, answer) in SEEDS.into_iter().zip(answers) {
            assert_eq!(
                hash(seed, &input[..length]),
                answer,
                "{length} bytes, seed {seed:#x}"
            );
        }
    }
}

#[test]
fn every_length_to_eight_stripes_has_the_reference_answer() {
    let input = input();
    for (seed, answer) in SEEDS.into_iter().zip(EVERY_LENGTH) {
        let answers: Vec<u8> = (0..=256)
            .flat_map(|length| hash(seed, &input[..length]).to_le_bytes())
            .collect();
        assert_eq!(hash(0, &answers), answer, "seed {seed:#x}");
    }
}

/// Any split gives the hash of the whole, and asking a prefix for its hash
/// changes nothing that follows.
#[test]
fn a_stream_does_not_depend_on_its_split() {
    let input = &input()[..100];
    for seed in SEEDS {
        assert_eq!(hash_parts(seed, std::iter::empty()), hash(seed, &[]));
        assert_eq!(hash_parts(seed, [input]), hash(seed, input));
        for split in 0..=input.len() {
            let (head, tail) = input.split_at(split);
            assert_eq!(hash_parts(seed, [head, &[], tail]), hash(seed, input));
            let mut state = Xxh64::with_seed(seed);
            state.update(head);
            assert_eq!(state.finish(), hash(seed, head), "prefix {split}");
            assert_eq!(state.finish_with(tail), hash(seed, input));
            assert_eq!(state.finish_with(&[]), hash(seed, head));
            if !tail.is_empty() {
                assert_eq!(state.finish_with(&tail[..1]), hash(seed, &input[..=split]));
            }
            state.update(&[]);
            assert_eq!(state.finish(), hash(seed, head), "empty after {split}");
            let mut fork = state.clone();
            state.update(tail);
            assert_eq!(state.finish(), hash(seed, input), "split {split}");
            fork.update(head);
            let twice = [head, head].concat();
            assert_eq!(fork.finish(), hash(seed, &twice), "clone at {split}");
        }
    }
}

/// Parts of every size up to past two stripes, through the trait.
#[test]
fn parts_of_every_size_give_the_hash_of_the_whole() {
    let input = &input()[..300];
    for size in 1..=70 {
        let mut state = Xxh64::default();
        for part in input.chunks(size) {
            Hasher::write(&mut state, part);
        }
        assert_eq!(Hasher::finish(&state), hash(0, input), "parts of {size}");
    }
}

#[test]
fn the_address_of_the_input_does_not_count() {
    let input = &input()[..100];
    let mut room = [0; 116];
    for offset in 0..16 {
        let place = &mut room[offset..offset + input.len()];
        place.copy_from_slice(input);
        assert_eq!(hash(1, place), hash(1, input), "offset {offset}");
    }
}

/// A log of a state shows none of the bytes it holds.
#[test]
fn the_debug_form_shows_no_input() {
    let mut state = Xxh64::new();
    state.update(b"private");
    assert_eq!(format!("{state:?}"), "Xxh64 { .. }");
}
