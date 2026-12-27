// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! FNV-1a gives the published values, and a split input gives those of the
//! whole.
//!
//! The expected values are those that RFC 9923 publishes in its test program
//! for the 64-bit hash, for four texts and for the same texts with the zero
//! byte that ends a string in C. The value for `"b"` is from the reference test
//! suite of the authors of FNV.

#![forbid(unsafe_code)]

use thin_rust_fnv::{BASIS, PRIME, fnv1a64, fold};

const PUBLISHED: [(&[u8], u64); 9] = [
    (b"", 0xcbf2_9ce4_8422_2325),
    (b"a", 0xaf63_dc4c_8601_ec8c),
    (b"b", 0xaf63_df4c_8601_f1a5),
    (b"foobar", 0x8594_4171_f739_67e8),
    (b"Hello!\x01\xff\xed", 0xbd51_ea70_94ee_6fa1),
    (b"\0", 0xaf63_bd4c_8601_b7df),
    (b"a\0", 0x089b_e207_b544_f1e4),
    (b"foobar\0", 0x3453_1ca7_168b_8f38),
    (b"Hello!\x01\xff\xed\0", 0xa0a0_fe4d_1127_ae93),
];

#[test]
fn the_published_texts_have_the_published_values() {
    for (text, value) in PUBLISHED {
        assert_eq!(fnv1a64(text), value, "{}", text.escape_ascii());
    }
}

/// The prime has the published form, and the basis is the FNV-0 hash of the
/// text that the authors specify.
#[test]
fn the_constants_are_the_specified_ones() {
    assert_eq!(PRIME, (1 << 40) + (1 << 8) + 0xb3);
    let text = br"chongo <Landon Curt Noll> /\../\";
    let basis = text.iter().fold(0_u64, |state, &byte| {
        state.wrapping_mul(PRIME) ^ u64::from(byte)
    });
    assert_eq!(basis, BASIS);
}

/// A caller may feed a sequence of byte strings, from the basis or from a
/// state of its own.
#[test]
fn a_split_input_folds_to_the_state_of_the_whole() {
    let whole: Vec<u8> = (0..=u8::MAX).rev().collect();
    for start in [BASIS, 0, 0x1000_0001, u64::MAX] {
        let expected = fold(start, &whole);
        for split in 0..=whole.len() {
            let (head, tail) = whole.split_at(split);
            assert_eq!(fold(fold(start, head), tail), expected, "split {split}");
        }
    }
    assert_ne!(fnv1a64(b"ab"), fnv1a64(b"ba"));
}

#[test]
fn a_constant_has_the_value_of_the_call() {
    const AT_COMPILE_TIME: u64 = fnv1a64(b"foobar");
    assert_eq!(AT_COMPILE_TIME, 0x8594_4171_f739_67e8);
}

#[test]
fn batches_keep_equal_runs_and_scalar_neighbors_in_order() {
    let inputs: &[&[u8]] = &[b"aa", b"ab", b"xy", b"aa", b"", b"end", b"z"];
    let prefix = thin_rust_fnv::fnv1a64(b"prefix");
    let mut out = [0; 7];
    thin_rust_fnv::fold_many(prefix, inputs, &mut out).unwrap();
    for (actual, bytes) in out.into_iter().zip(inputs) {
        assert_eq!(actual, thin_rust_fnv::fold(prefix, bytes));
    }
}
