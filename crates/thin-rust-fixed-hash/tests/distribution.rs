// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! How evenly the hashes of ordinary keys spread, with the bounds that the
//! README states.
//!
//! Every input is fixed, so a run repeats exactly and no bound fails by chance.

#![forbid(unsafe_code)]

mod support;

use std::hash::Hasher;

use support::one;
use thin_rust_fixed_hash::FixedHasher;
use thin_rust_testkit::rng::Xoshiro256;

/// The bound on [`excess`], which a random function passes about once in 3.5
/// million sets of keys.
const MOST: f64 = 5.0;

/// How far the χ² statistic of the hashes in equal bins lies above that of a
/// random function, in standard deviations (Wilson and Hilferty).
fn excess(hashes: &[u64], bins: u16, bin: impl Fn(u64) -> u16) -> f64 {
    let mut counts = vec![0_u32; usize::from(bins)];
    for &hash in hashes {
        counts[usize::from(bin(hash))] += 1;
    }
    let expected = f64::from(counts.iter().sum::<u32>()) / f64::from(bins);
    assert!(expected >= 5.0, "too few keys for {bins} bins");
    let statistic: f64 = counts
        .iter()
        .map(|&count| (f64::from(count) - expected).powi(2) / expected)
        .sum();
    let freedom = f64::from(bins - 1);
    let shape = 2.0 / (9.0 * freedom);
    ((statistic / freedom).cbrt() - (1.0 - shape)) / shape.sqrt()
}

/// No two of the hashes are equal, and the bits that a table uses are even: the
/// low ones, which choose a place, and the top seven, which the standard map
/// stores as a tag.
fn assert_even(name: &str, mut hashes: Vec<u64>) {
    let low = excess(&hashes, 1 << 10, |hash| {
        let [a, b, ..] = hash.to_le_bytes();
        u16::from_le_bytes([a, b]) & 0x3ff
    });
    let top = excess(&hashes, 1 << 7, |hash| {
        u16::from(hash.to_be_bytes()[0] >> 1)
    });
    assert!(low < MOST, "{name}: low bits {low:.2}");
    assert!(top < MOST, "{name}: top bits {top:.2}");
    let count = hashes.len();
    hashes.sort_unstable();
    hashes.dedup();
    assert_eq!(hashes.len(), count, "{name}: equal hashes");
}

/// Counters, and counters whose low bits are all zero, as in addresses and
/// packed fields.
#[test]
fn integers_spread_evenly() {
    for shift in [0, 1, 4, 12, 16, 32, 40, 48] {
        let words = (0..1_u64 << 16).map(|n| n << shift);
        let hashes = words.map(|word| one(|h| h.write_u64(word))).collect();
        assert_even(&format!("counter << {shift}"), hashes);
    }
    let triples = (0..1_u32 << 16).map(|n| {
        one(|h| {
            h.write_u32(n >> 8);
            h.write_u32(n & 0xf);
            h.write_u32(n >> 4 & 0xf);
        })
    });
    assert_even("three small fields", triples.collect());
}

/// Every text of one to three letters.
#[test]
fn short_texts_spread_evenly() {
    let mut texts = vec![Vec::new()];
    let mut start = 0;
    for _ in 0..3 {
        let end = texts.len();
        for index in start..end {
            for letter in b'a'..=b'z' {
                let mut text = texts[index].clone();
                text.push(letter);
                texts.push(text);
            }
        }
        start = end;
    }
    let texts = &texts[1..];
    assert_eq!(texts.len(), 26 + 26 * 26 + 26 * 26 * 26);
    let written = texts.iter().map(|text| one(|h| h.write(text)));
    assert_even("short texts", written.collect());
    let whole = texts.iter().map(|text| FixedHasher::hash_terminal(0, text));
    assert_even("short whole keys", whole.collect());
}

/// Names that differ in a number after a common prefix of each length class,
/// and before a common suffix.
#[test]
fn common_prefixes_and_suffixes_spread_evenly() {
    let long = "http://example.org/a/collection/of/some/length/with/items/";
    for (prefix, suffix) in [
        ("n", ""),
        ("urn:ex:", ""),
        ("http://example.org/i/", ""),
        ("http://example.org/collection/i/", ""),
        (long, ""),
        ("", "/of/a/common/suffix"),
        ("", long),
    ] {
        let names: Vec<String> = (0..1 << 15)
            .map(|n| format!("{prefix}{n}{suffix}"))
            .collect();
        let written = names.iter().map(|name| one(|h| h.write(name.as_bytes())));
        assert_even(&format!("{prefix}#{suffix}"), written.collect());
        let whole = names
            .iter()
            .map(|name| FixedHasher::hash_terminal(0, name.as_bytes()));
        assert_even(&format!("whole {prefix}#{suffix}"), whole.collect());
    }
}

/// Keys of zeros with few bits set, where differences could cancel: at most two
/// of 256 bits, and exactly three of 136.
#[test]
fn sparse_keys_spread_evenly() {
    let key = |len: usize, bits: &[usize]| {
        let mut key = [0_u8; 32];
        for bit in bits {
            key[bit / 8] |= 1 << (bit % 8);
        }
        let bytes = &key[..len];
        (
            one(|h| h.write(bytes)),
            FixedHasher::hash_terminal(0, bytes),
        )
    };
    let mut hashes = vec![key(32, &[])];
    for a in 0..256 {
        hashes.push(key(32, &[a]));
        hashes.extend((0..a).map(|b| key(32, &[a, b])));
    }
    assert_eq!(hashes.len(), 1 + 256 + 32_640);
    for a in 0..136 {
        for b in 0..a {
            hashes.extend((0..b).map(|c| key(17, &[a, b, c])));
        }
    }
    let (written, whole): (Vec<u64>, Vec<u64>) = hashes.into_iter().unzip();
    assert_even("sparse", written);
    assert_even("sparse whole keys", whole);
}

/// The random inputs for each input bit.
const SAMPLES: u32 = 1 << 11;
/// How far from one half the share of flipped output bits may lie. It is more
/// than five standard deviations of a random function at [`SAMPLES`] inputs.
const TOLERANCE: f64 = 0.06;

/// For each bit of random inputs of `len` bytes, the share of inputs where
/// flipping it flips each bit of the output, as the greatest distance from one
/// half.
fn worst_avalanche(len: usize, hash: impl Fn(&[u8]) -> u64) -> f64 {
    let mut rng = Xoshiro256::from_seed(len as u64);
    let mut input = vec![0; len];
    let mut worst = 0_f64;
    for bit in 0..8 * len {
        // The counts of the 64 output bits: each plane holds one binary digit of
        // all of them.
        let mut planes = [0_u64; 12];
        for _ in 0..SAMPLES {
            for part in input.chunks_mut(8) {
                part.copy_from_slice(&rng.next_u64().to_le_bytes()[..part.len()]);
            }
            let before = hash(&input);
            input[bit / 8] ^= 1 << (bit % 8);
            let mut carry = before ^ hash(&input);
            for plane in &mut planes {
                (*plane, carry) = (*plane ^ carry, *plane & carry);
            }
            assert_eq!(carry, 0, "the planes hold every count");
        }
        for output in 0..64 {
            let digits = planes.iter().map(|plane| (plane >> output & 1) as u32);
            let count = digits.rev().fold(0, |count, digit| 2 * count + digit);
            worst = worst.max((f64::from(count) / f64::from(SAMPLES) - 0.5).abs());
        }
    }
    worst
}

/// Each input bit reaches each output bit: for integers, and for one length of
/// each way that a slice is taken.
///
/// A length of one or two bytes has too few inputs for the samples to say more
/// than [`short_texts_spread_evenly`] does.
#[test]
fn every_input_bit_flips_every_output_bit_half_the_time() {
    let word = |bytes: &[u8]| u64::from_le_bytes(bytes.try_into().unwrap());
    let worst = worst_avalanche(8, |bytes| one(|h| h.write_u64(word(bytes))));
    assert!(worst < TOLERANCE, "u64: {worst:.4}");
    let wide = |bytes: &[u8]| u128::from_le_bytes(bytes.try_into().unwrap());
    let worst = worst_avalanche(16, |bytes| one(|h| h.write_u128(wide(bytes))));
    assert!(worst < TOLERANCE, "u128: {worst:.4}");
    for len in [3, 7, 12, 24, 40] {
        let worst = worst_avalanche(len, |bytes| one(|h| h.write(bytes)));
        assert!(worst < TOLERANCE, "{len} bytes: {worst:.4}");
        let worst = worst_avalanche(len, |bytes| FixedHasher::hash_terminal(0, bytes));
        assert!(worst < TOLERANCE, "{len} bytes, whole key: {worst:.4}");
    }
}
