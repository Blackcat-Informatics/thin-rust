// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Each stream gives its known outputs, and the numbers from −1 to 1 are
//! exact.
//!
//! The outputs for the seed 1234567 are those that the Rosetta Code task
//! "Pseudo-random numbers/Splitmix64" lists. The other expected words were
//! computed outside Rust with integers of any size: from the counter and
//! increment of Steele, Lea and Flood with variant 13 of Stafford's mixers, and
//! from Knuth's recurrence. The generator in the paper of Steele, Lea and Flood
//! mixes with other constants and is not the source of any value. The four
//! expected numbers of `signed_unit_step` are pinned: test data that exists
//! was made from them.

#![forbid(unsafe_code)]

use std::collections::HashSet;

use thin_rust_mix::{
    GOLDEN_GAMMA, LCG64_MMIX_INCREMENT, lcg64_next, signed_unit, signed_unit_next,
    signed_unit_next_nonzero, signed_unit_nonzero, signed_unit_step, signed_unit_step_nonzero,
    splitmix64_finalize, splitmix64_next, splitmix64_step,
};

#[test]
fn the_generator_gives_the_outputs_that_rosetta_code_lists() {
    let mut state = 1_234_567;
    let outputs = [(); 5].map(|()| splitmix64_next(&mut state));
    assert_eq!(
        outputs,
        [
            6_457_827_717_110_365_317,
            3_203_168_211_198_807_973,
            9_817_491_932_198_370_423,
            4_593_380_528_125_082_431,
            16_408_922_859_458_223_821,
        ]
    );
}

/// The state is a counter, so the stream from [`GOLDEN_GAMMA`] is the one from
/// zero without its first output.
#[test]
fn the_generator_counts_from_its_seed() {
    let mut state = 0;
    let outputs = [(); 8].map(|()| splitmix64_next(&mut state));
    assert_eq!(
        outputs,
        [
            0xe220_a839_7b1d_cdaf,
            0x6e78_9e6a_a1b9_65f4,
            0x06c4_5d18_8009_454f,
            0xf88b_b8a8_724c_81ec,
            0x1b39_896a_51a8_749b,
            0x53cb_9f0c_747e_a2ea,
            0x2c82_9abe_1f45_32e1,
            0xc584_133a_c916_ab3c,
        ]
    );
    assert_eq!(state, GOLDEN_GAMMA.wrapping_mul(8));
    let mut state = GOLDEN_GAMMA;
    assert_eq!([(); 7].map(|()| splitmix64_next(&mut state)), outputs[1..]);
}

#[test]
fn the_step_feeds_its_own_output() {
    let mut state = 0xc057;
    let outputs = [(); 8].map(|()| {
        state = splitmix64_step(state);
        state
    });
    assert_eq!(
        outputs,
        [
            0x1c22_a3b7_31bc_110e,
            0x5973_9f6f_16cd_4b42,
            0x6f5f_6c53_8c96_cfa8,
            0xae1a_77b8_eb2f_2665,
            0x7e4e_cf20_f8e6_7c2f,
            0xfe83_248d_bb90_6bf0,
            0x2b62_fec6_6b02_87ad,
            0x1d53_503c_adfa_1e99,
        ]
    );
}

/// A caller that draws a word for an index relies on both.
#[test]
fn the_step_of_an_index_is_fixed_and_never_repeats() {
    assert_eq!(
        [0, 1, 2, 3].map(splitmix64_step),
        [
            0xe220_a839_7b1d_cdaf,
            0x910a_2dec_8902_5cc1,
            0x9758_35de_1c97_56ce,
            0x1d0b_14e4_db01_8fed,
        ]
    );
    let drawn: HashSet<u64> = (0..4096).map(splitmix64_step).collect();
    assert_eq!(drawn.len(), 4096);
}

#[test]
fn the_finalizer_is_the_output_function() {
    const AT_COMPILE_TIME: u64 = splitmix64_finalize(GOLDEN_GAMMA);
    assert_eq!(AT_COMPILE_TIME, 0xe220_a839_7b1d_cdaf);
    assert_eq!(splitmix64_finalize(0), 0);
}

/// The increment `g` is odd and the greatest word with `g² + 2^64 g ≤ 2^128`,
/// which is the equation of the golden ratio in integers.
#[test]
fn the_increment_is_the_golden_ratio() {
    let below = |word: u64| {
        let word = u128::from(word);
        word.checked_mul(word + (1 << 64)).is_some()
    };
    assert_eq!(GOLDEN_GAMMA % 2, 1);
    assert!(below(GOLDEN_GAMMA));
    assert!(!below(GOLDEN_GAMMA + 1));
}

#[test]
fn a_number_counts_steps_up_from_minus_one() {
    let bits = |word| signed_unit(word).to_bits();
    assert_eq!(bits(0), (-1.0_f64).to_bits());
    assert_eq!(bits(0x7ff), (-1.0_f64).to_bits(), "the low 11 bits");
    assert_eq!(bits(0x800), (-1.0 + f64::EPSILON).to_bits());
    assert_eq!(bits(1 << 62), (-0.5_f64).to_bits());
    assert_eq!(bits(1 << 63), 0.0_f64.to_bits(), "positive zero");
    assert_eq!(bits(u64::MAX), (1.0 - f64::EPSILON).to_bits());
}

/// The fused form of the same map, `2 (n / 2^53) − 1`, rounds once at most.
/// Equal bits show that the plain product and difference do not round.
#[test]
fn a_number_has_the_bits_of_the_fused_form() {
    let mut state = 0;
    for _ in 0..4096 {
        let word = splitmix64_next(&mut state);
        for word in [
            word,
            word >> 40,
            u64::MAX - (word >> 40),
            (1 << 63) ^ (word >> 40),
        ] {
            #[expect(clippy::cast_precision_loss, reason = "both have at most 54 bits")]
            let fraction = (word >> 11) as f64 / (1_u64 << 53) as f64;
            let fused = fraction.mul_add(2.0, -1.0);
            assert_eq!(signed_unit(word).to_bits(), fused.to_bits(), "{word:#x}");
        }
    }
}

#[test]
fn zero_alone_takes_the_substitute() {
    let zero = 1 << 63;
    let step = 1 << 11;
    assert_eq!(
        signed_unit_nonzero(zero, 0.25).to_bits(),
        0.25_f64.to_bits()
    );
    assert_eq!(
        signed_unit_nonzero(zero + step - 1, 0.125).to_bits(),
        0.125_f64.to_bits()
    );
    for (word, number) in [
        (zero + step, f64::EPSILON),
        (zero - step, -f64::EPSILON),
        (0, -1.0),
    ] {
        assert_eq!(signed_unit_nonzero(word, 0.25).to_bits(), number.to_bits());
    }
}

#[test]
fn the_streams_of_numbers_follow_the_streams_of_words() {
    let mut word = 0x00c0_ffee;
    let (mut plain, mut nonzero) = (word, word);
    for _ in 0..1000 {
        let expected = signed_unit(splitmix64_next(&mut word)).to_bits();
        assert_eq!(signed_unit_next(&mut plain).to_bits(), expected);
        assert_eq!(
            signed_unit_next_nonzero(&mut nonzero, 0.25).to_bits(),
            expected
        );
    }
    assert_eq!([plain, nonzero], [word; 2]);
    let (mut plain, mut nonzero) = (word, word);
    for _ in 0..1000 {
        word = splitmix64_step(word);
        let expected = signed_unit(word).to_bits();
        assert_eq!(signed_unit_step(&mut plain).to_bits(), expected);
        assert_eq!(
            signed_unit_step_nonzero(&mut nonzero, 0.25).to_bits(),
            expected
        );
    }
    assert_eq!([plain, nonzero], [word; 2]);
}

/// The states before the one that draws zero, found by running the step
/// backwards through its inverse, give the substitute through both streams.
#[test]
fn a_stream_replaces_a_zero_it_draws() {
    /// Undoes `word ^ (word >> shift)`.
    fn unshift(word: u64, shift: u32) -> u64 {
        (0..64 / shift).fold(word, |found, _| word ^ (found >> shift))
    }
    /// The inverse of an odd word modulo 2^64.
    fn inverse(odd: u64) -> u64 {
        (0..6).fold(odd, |found, _| {
            found.wrapping_mul(2_u64.wrapping_sub(odd.wrapping_mul(found)))
        })
    }
    let zero = 1 << 63;
    let word = unshift(zero, 31).wrapping_mul(inverse(0x94d0_49bb_1331_11eb));
    let word = unshift(word, 27).wrapping_mul(inverse(0xbf58_476d_1ce4_e5b9));
    let before = unshift(word, 30).wrapping_sub(GOLDEN_GAMMA);
    assert_eq!(splitmix64_step(before), zero);
    let mut out = [0.0];
    let mut state = before;
    thin_rust_mix::fill_signed_unit_nonzero(&mut state, &mut out, -0.25);
    assert_eq!(out[0].to_bits(), (-0.25_f64).to_bits());

    for draw in [signed_unit_next_nonzero, signed_unit_step_nonzero] {
        let mut state = before;
        assert_eq!(draw(&mut state, 0.25).to_bits(), 0.25_f64.to_bits());
    }
    for draw in [signed_unit_next, signed_unit_step] {
        let mut state = before;
        assert_eq!(draw(&mut state).to_bits(), 0.0_f64.to_bits());
    }
}

#[test]
fn the_stream_of_numbers_keeps_its_pinned_bits() {
    let mut state = 0x5eed_f00d_7e57_0001;
    assert_eq!(
        [(); 4].map(|()| signed_unit_step(&mut state).to_bits()),
        [
            0xbfe3_2f3e_089e_410c,
            0x3fd1_35dc_efd8_9f24,
            0xbfe8_5639_5966_f3e8,
            0xbfe3_5941_0f7c_4b20,
        ]
    );
}

#[test]
fn the_linear_generator_follows_its_recurrence() {
    let mut state = 0;
    assert_eq!(
        [(); 4].map(|()| lcg64_next(&mut state, LCG64_MMIX_INCREMENT)),
        [
            1_442_695_040_888_963_407,
            1_876_011_003_808_476_466,
            11_166_244_414_315_200_793,
            7_401_132_627_792_533_940,
        ]
    );
    for _ in 4..1000 {
        let _ = lcg64_next(&mut state, LCG64_MMIX_INCREMENT);
    }
    assert_eq!(state, 902_429_759_771_004_424);
    // The increment is the caller's.
    let mut state = 1;
    assert_eq!(lcg64_next(&mut state, 1), 6_364_136_223_846_793_006);
}

#[test]
fn partitioned_draws_match_the_counter_across_wrap() {
    use thin_rust_mix::{fill_signed_unit, fill_splitmix64, splitmix64_at};
    let seed = u64::MAX - 1;
    let mut state = seed;
    let mut scalar = seed;
    let mut words = [0; 7];
    fill_splitmix64(&mut state, &mut []);
    fill_splitmix64(&mut state, &mut words[..2]);
    fill_splitmix64(&mut state, &mut words[2..]);
    for (i, word) in words.into_iter().enumerate() {
        assert_eq!(word, splitmix64_next(&mut scalar));
        assert_eq!(word, splitmix64_at(seed, i as u64));
    }
    assert_eq!(state, scalar);
    assert_eq!(splitmix64_at(seed, u64::MAX), splitmix64_finalize(seed));
    let mut floats = [0.0; 7];
    let mut other = seed;
    fill_signed_unit(&mut other, &mut floats);
    assert_eq!(
        floats.map(f64::to_bits),
        words.map(|w| signed_unit(w).to_bits())
    );
    assert_eq!(other, state);
}
