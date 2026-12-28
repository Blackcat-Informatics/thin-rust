// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The streams against pinned outputs, and the draws made from them.

#![forbid(unsafe_code)]
#![expect(clippy::cast_possible_truncation, reason = "the case bounds the value")]

#[cfg(not(target_arch = "wasm32"))]
mod support;

use thin_rust_testkit::rng::{
    LCG64_MMIX_INCREMENT, SplitMix64, Xoshiro256, lcg64_next, permute, shuffle, signed_unit_stream,
    splitmix64_bytes, splitmix64_next, xorshift64_next, xoshiro256_bytes,
};

fn byte_streams_are_the_little_endian_words_truncated_to_the_length() {
    let mut rng = Xoshiro256::from_seed(7);
    let mut words = rng.next_u64().to_le_bytes().to_vec();
    words.extend_from_slice(&rng.next_u64().to_le_bytes());
    assert_eq!(xoshiro256_bytes(11, 7), words[..11]);
    let mut state = 11;
    let first = splitmix64_next(&mut state).to_le_bytes();
    assert_eq!(splitmix64_bytes(5, 11), first[..5]);
    assert_eq!(xoshiro256_bytes(0, 7), []);
    let mut scratch = [0; 11];
    let mut stream = Xoshiro256::from_seed(7);
    stream.fill_bytes(&mut []);
    stream.fill_bytes(&mut scratch);
    assert_eq!(scratch, words[..11]);
    assert_eq!(stream.next_u64(), rng.next_u64(), "partial word consumed");
    let mut stream = SplitMix64::new(11);
    stream.fill_bytes(&mut scratch[..5]);
    assert_eq!(scratch[..5], first[..5]);
    assert_eq!(stream.next_u64(), splitmix64_next(&mut state));
}

fn below_reduces_the_splitmix64_stream_modulo_the_bound() {
    // The first outputs from seed 0 (pinned below) modulo 10.
    let mut generator = SplitMix64::new(0);
    let drawn: Vec<u64> = (0..6).map(|_| generator.below(10)).collect();
    assert_eq!(drawn, [5, 0, 9, 4, 7, 0]);
    let mut generator = SplitMix64::new(0);
    // The first output is below `u64::MAX`, so the widest bound returns it whole.
    assert_eq!(generator.below(u64::MAX), 0xE220_A839_7B1D_CDAF);
    assert_eq!(generator.below(1), 0);
    let mut by_index = SplitMix64::new(0);
    let indices: Vec<usize> = (0..6).map(|_| by_index.below_usize(10)).collect();
    assert_eq!(indices, [5, 0, 9, 4, 7, 0]);
}

fn permute_is_a_deterministic_permutation_that_reaches_every_arrangement() {
    let items: Vec<u32> = (0..6).collect();
    let a = permute(&items, 7);
    let mut in_place = [0, 1, 2, 3, 4, 5];
    shuffle(&mut in_place, 7);
    assert_eq!(in_place, [3, 5, 1, 2, 4, 0]);
    assert_eq!(a, in_place);
    assert_eq!(a, permute(&items, 7), "the same seed, the same order");
    let mut sorted = a;
    sorted.sort_unstable();
    assert_eq!(sorted, items, "an arrangement of the same items");
    // Neighbours: the empty and one-element inputs are returned as they are.
    assert_eq!(permute::<u32>(&[], 1), Vec::<u32>::new());
    assert_eq!(permute(&[9u32], 1), [9]);
    // Every one of the 3! arrangements of three items appears over enough seeds.
    let mut seen = std::collections::BTreeSet::new();
    for seed in 0..200 {
        seen.insert(permute(&[0u8, 1, 2], seed));
    }
    assert_eq!(seen.len(), 6);
}

#[cfg(not(target_arch = "wasm32"))]
fn below_zero_has_no_value() {
    let text = support::panic_text(|| {
        let _ = SplitMix64::new(0).below(0);
    });
    assert!(text.contains("divisor of zero"), "{text}");
}

/// Marsaglia's `xorshift64` `(13, 7, 17)` from the seeds the existing
/// fixtures use, and from 1, whose first output is the published one.
fn xorshift64_matches_the_pinned_reference_outputs() {
    for (seed, expected) in [
        (
            0x2545_F491_4F6C_DD1D_u64,
            [
                0x7F6C_280B_EAA8_E3E7,
                0xE471_1987_1CF9_ABE0,
                0x3517_4A41_58B8_A0B7,
                0x62CE_1FFA_D85B_1C36,
            ],
        ),
        (
            0x9E37_79B9_7F4A_7C15,
            [
                0xDC1B_77AE_0BF3_4DAD,
                0x64F0_EEB9_026E_6076,
                0x7B07_CE91_E590_6136,
                0x305F_050C_368D_CC74,
            ],
        ),
        (
            1,
            [
                0x0000_0000_4082_2041,
                0x1000_4106_0C01_1441,
                0x9B1E_842F_6E86_2629,
                0xF554_F503_555D_8025,
            ],
        ),
    ] {
        let mut state = seed;
        let observed: Vec<u64> = (0..4).map(|_| xorshift64_next(&mut state)).collect();
        assert_eq!(observed, expected, "seed {seed:#x}");
        assert_eq!(state, expected[3], "the output is the state");
    }
    let mut zero = 0;
    assert_eq!(xorshift64_next(&mut zero), 0, "zero is a fixed point");
}

/// The 64-bit LCG under both increments the existing fixtures use.
fn lcg64_matches_the_pinned_reference_outputs() {
    for (seed, increment, expected) in [
        (
            0x2545_F491_4F6C_DD1D_u64,
            LCG64_MMIX_INCREMENT,
            [
                0x78DC_9D8B_3D1C_C268,
                0x3765_A806_006F_4597,
                0xE188_6FBB_935F_A5DA,
                0x9C3A_48CE_9260_CEA1,
            ],
        ),
        (
            0x9E37_79B9_7F4A_7C15,
            LCG64_MMIX_INCREMENT,
            [
                0x2CEA_EE21_BF46_BC00,
                0xAA80_754D_1A1A_8D4F,
                0xB3C4_904A_6D27_8932,
                0xBC69_CF42_7684_6D19,
            ],
        ),
        (
            0x2545_F491_4F6C_DD1D,
            1,
            [
                0x64D7_220C_45B5_411A,
                0x75AE_AE21_C84A_5793,
                0x0743_8468_B312_51D8,
                0x013A_242B_538A_8AF9,
            ],
        ),
        (
            0x9E37_79B9_7F4A_7C15,
            1,
            [
                0x18E5_72A2_C7DF_3AB2,
                0xE8C9_7B68_E1F5_9F4B,
                0xD97F_A4F7_8CDA_3530,
                0x2169_AA9F_37AE_2971,
            ],
        ),
    ] {
        let mut state = seed;
        let observed: Vec<u64> = (0..4).map(|_| lcg64_next(&mut state, increment)).collect();
        assert_eq!(observed, expected, "seed {seed:#x}, increment {increment}");
        assert_eq!(state, expected[3], "the output is the state");
    }
}

fn splitmix64_matches_the_reference_outputs() {
    // The published first outputs from seed 0.
    let mut generator = SplitMix64::new(0);
    assert_eq!(generator.next_u64(), 0xE220_A839_7B1D_CDAF);
    assert_eq!(generator.next_u64(), 0x6E78_9E6A_A1B9_65F4);
    assert_eq!(generator.next_u64(), 0x06C4_5D18_8009_454F);
}

fn up_to_stays_in_bounds_and_reaches_both_ends() {
    let mut generator = Xoshiro256::from_seed(7);
    let mut seen = [false; 5];
    for _ in 0..10_000 {
        let value = generator.up_to(4);
        seen[value as usize] = true;
    }
    assert_eq!(seen, [true; 5]);
    assert_eq!(generator.up_to(0), 0);
}

/// Fixtures draw vectors from [`signed_unit_stream`]. This test pins the first eight
/// values from seed 0 and from seed `0xC0FFEE`, as `binary64` bit patterns,
/// so that a change to the stream cannot silently move what those
/// fixtures contain. Each value is exact: 53 bits over 2^53, doubled,
/// minus one.
fn signed_unit_stream_matches_the_pinned_reference_outputs() {
    const SEED_ZERO: [u64; 8] = [
        0x3FE8_882A_0E5E_C772,
        0xBFC1_8761_955E_46A0,
        0xBFEE_4EE8_B9DF_FDB0,
        0x3FEE_22EE_2A1C_9320,
        0xBFE9_319D_A56B_95E4,
        0xBFD6_1A30_79C5_C0B0,
        0xBFE4_DF59_5078_2EB4,
        0x3FE1_6104_CEB2_45AA,
    ];
    const SEED_C0FFEE: [u64; 8] = [
        0x3FE2_A085_BEA4_1634,
        0x3FEB_3916_EAF3_A1C0,
        0x3FAE_FA4E_9285_A9C0,
        0xBFD2_C71F_BB54_2D7C,
        0x3FE0_D175_B85A_2B4A,
        0x3FE9_1F7C_CA8E_9890,
        0xBFED_CD52_36CD_7C00,
        0x3FE7_E914_A508_AA64,
    ];
    for (seed, expected) in [(0, SEED_ZERO), (0x00C0_FFEE, SEED_C0FFEE)] {
        let observed: Vec<u64> = signed_unit_stream(8, seed)
            .into_iter()
            .map(f64::to_bits)
            .collect();
        assert_eq!(observed, expected, "seed {seed:#x}");
    }
    // The first value from seed 0 is the first `SplitMix64` output
    // (pinned above), scaled: 0xE220_A839_7B1D_CDAF >> 11 over 2^53,
    // doubled, minus one.
    assert_eq!(
        signed_unit_stream(1, 0)[0].to_bits(),
        0.766_621_616_427_285_2_f64.to_bits(),
        "the first value from seed 0"
    );
}

thin_rust_testkit::harness_main!(
    byte_streams_are_the_little_endian_words_truncated_to_the_length,
    below_reduces_the_splitmix64_stream_modulo_the_bound,
    permute_is_a_deterministic_permutation_that_reaches_every_arrangement,
    #[cfg(not(target_arch = "wasm32"))]
    below_zero_has_no_value,
    xorshift64_matches_the_pinned_reference_outputs,
    lcg64_matches_the_pinned_reference_outputs,
    splitmix64_matches_the_reference_outputs,
    up_to_stays_in_bounds_and_reaches_both_ends,
    signed_unit_stream_matches_the_pinned_reference_outputs,
);
