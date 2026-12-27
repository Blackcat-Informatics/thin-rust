// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! What a caller may build on: words, fields, packing and refusals.

#![forbid(unsafe_code)]

mod support;

use std::collections::HashSet;
use std::hash::{BuildHasher, Hash, Hasher};

use support::one;
use thin_rust_fixed_hash::{FixedHasher, FixedState, hash_one, pack_short_bytes};
use thin_rust_testkit::rng::{Xoshiro256, xoshiro256_bytes};

/// A `usize` counts as a `u64`, so 32-bit and 64-bit targets agree.
#[test]
fn every_width_of_an_integer_is_one_word() {
    for value in [0_u8, 1, 0x7f, 0xff] {
        let word = one(|h| h.write_u64(value.into()));
        assert_eq!(one(|h| h.write_u8(value)), word);
        assert_eq!(one(|h| h.write_u16(value.into())), word);
        assert_eq!(one(|h| h.write_u32(value.into())), word);
        assert_eq!(one(|h| h.write_usize(value.into())), word);
    }
}

/// The sign of an `isize` reaches the upper half of the word on a 32-bit target
/// too, in the driven hasher and in the one behind `hash_one`.
#[test]
fn an_isize_counts_as_an_i64() {
    for value in [isize::MIN, -1, 0, 1, isize::MAX] {
        let word = one(|h| h.write_i64(value as i64));
        assert_eq!(one(|h| h.write_isize(value)), word, "{value}");
        assert_eq!(hash_one(&value), word, "{value}");
    }
}

/// A field of bytes keeps the integers on both sides and its own length apart,
/// the empty field included.
#[test]
fn neighboring_fields_stay_apart() {
    let mut rng = Xoshiro256::from_seed(0x7368_6172_6564);
    for round in 0..1 << 12 {
        let (left, right) = (rng.next_u64(), rng.next_u64());
        let mut bytes = xoshiro256_bytes(round % 66, rng.next_u64());
        let hash = |left, bytes: &[u8], right| {
            one(|h| {
                h.write_u64(left);
                h.write(bytes);
                h.write_u64(right);
            })
        };
        let expected = hash(left, &bytes, right);
        assert_ne!(expected, hash(left ^ 1, &bytes, right));
        assert_ne!(expected, hash(left, &bytes, right ^ (1 << 63)));
        assert_ne!(expected, hash(right, &bytes, left));
        bytes.push(0);
        assert_ne!(expected, hash(left, &bytes, right));
    }
}

/// A map takes the hash of a key from `hash_one`, which chooses the form of the
/// round once, and a caller may drive the hasher, which chooses it in each call.
#[test]
fn a_map_and_a_driven_hasher_agree() {
    fn agree(key: impl Hash) {
        let driven = one(|h| key.hash(h));
        assert_eq!(FixedState::new().hash_one(&key), driven);
        assert_eq!(hash_one(&key), driven);
    }
    for len in [0, 3, 16, 17, 32, 33, 64, 65, 200] {
        let bytes = xoshiro256_bytes(len, 0x6472_6976_656e);
        agree(bytes.as_slice());
        agree((7_u8, u128::MAX, bytes.as_slice(), "name", len));
    }
}

/// Fields of zeros, ones and single bits, whose differences could cancel between
/// two updates.
#[test]
fn fields_of_zeros_and_ones_do_not_cancel() {
    let edges = [
        0,
        1,
        0xffff_ffff,
        1 << 32,
        1 << 63,
        u64::MAX - 1,
        u64::MAX,
        0x5555_5555_5555_5555,
        0xaaaa_aaaa_aaaa_aaaa,
    ];
    for as_bytes in [false, true] {
        let mut seen = HashSet::with_hasher(FixedState::new());
        for first in edges {
            for second in edges {
                for third in edges {
                    let pair = u128::from(first) | u128::from(second) << 64;
                    let hash = one(|h| {
                        if as_bytes {
                            h.write(&pair.to_le_bytes());
                        } else {
                            h.write_u128(pair);
                        }
                        h.write_u128(u128::from(third) | 3 << 64);
                    });
                    assert!(seen.insert(hash), "{first:#x}, {second:#x}, {third:#x}");
                }
            }
        }
        assert_eq!(seen.len(), 729);
    }
}

#[test]
fn packing_keeps_every_byte_in_its_place() {
    let bytes = xoshiro256_bytes(32, 0x7061_636b_6279_7465);
    for offset in 0..8 {
        for len in 0..=16 {
            let input = &bytes[offset..offset + len];
            let mut expected = [0; 16];
            expected[..len].copy_from_slice(input);
            assert_eq!(pack_short_bytes(input), u128::from_le_bytes(expected));
        }
    }
}

#[test]
#[should_panic(expected = "at most 16 bytes")]
fn packing_refuses_what_does_not_fit() {
    let _ = pack_short_bytes(&[0; 17]);
}

/// Runs `operation` once with every call of `progress` accepted, then once for
/// each call with that one refused, and checks that nothing follows a refusal.
/// Gives the calls of the accepted run.
fn refuse_each_call(
    mut operation: impl FnMut(&mut dyn FnMut(u64) -> Result<(), usize>) -> Result<(), usize>,
) -> Vec<u64> {
    let mut calls = Vec::new();
    let accepted = operation(&mut |units| {
        calls.push(units);
        Ok(())
    });
    assert_eq!(accepted, Ok(()));
    for refused in 0..calls.len() {
        let mut heard = 0;
        let result = operation(&mut |_| {
            heard += 1;
            if heard > refused {
                Err(refused)
            } else {
                Ok(())
            }
        });
        assert_eq!(result, Err(refused));
        assert_eq!(heard, refused + 1, "a call after the refusal");
    }
    calls
}

/// The calls name every block before it is read, and an accepted run gives the
/// plain result.
#[test]
fn a_refusal_ends_the_work_and_leaves_the_hasher() {
    for (len, blocks) in [
        (0, &[0][..]),
        (16, &[16]),
        (17, &[32]),
        (32, &[32]),
        (33, &[64]),
        (64, &[64]),
        (65, &[64, 64]),
        (128, &[64, 64]),
        (129, &[64, 64, 64]),
    ] {
        let bytes = xoshiro256_bytes(len, 0x7072_6f67_7265_7373);
        let calls = [&[0], blocks, &[0]].concat();
        let start = one(|h| h.write_u64(7));
        let written = one(|h| {
            h.write_u64(7);
            h.write(&bytes);
        });
        let write_calls = refuse_each_call(|progress| {
            let mut hasher = FixedHasher::default();
            hasher.write_u64(7);
            let result = hasher.try_write(&bytes, progress);
            let expected = if result.is_ok() { written } else { start };
            assert_eq!(hasher.finish(), expected);
            result
        });
        assert_eq!(write_calls, calls, "{len} bytes");
        let whole_calls = refuse_each_call(|progress| {
            let hash = FixedHasher::try_hash_terminal(3, &bytes, progress)?;
            assert_eq!(hash, FixedHasher::hash_terminal(3, &bytes));
            Ok(())
        });
        assert_eq!(whole_calls, calls, "{len} bytes");
    }
}
