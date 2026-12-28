// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Frozen values of the hasher.
//!
//! They are recorded answers of the function that defines the value. A change of
//! any of them is a change of the function. They prove no quality, which
//! `distribution.rs` measures.

#![forbid(unsafe_code)]

mod support;
mod vectors;

use core::fmt::Write as _;
use core::hash::Hasher;

use support::one;
use thin_rust_fixed_hash::FixedHasher;
use thin_rust_testkit::rng::Xoshiro256;
use thin_rust_testkit::vectors::{VerifiedVectors, answer_digest};
use vectors::ANSWERS;

/// Integers of every width, slices and whole keys of every way that they are
/// taken, and chains of fields. The file states the forms of a record.
#[test]
fn every_recorded_answer_is_given() {
    let hex = |field: &str| u64::from_str_radix(field, 16).unwrap();
    let byte = |field: &str| u8::try_from(hex(field)).unwrap();
    let half = |field: &str| u32::try_from(hex(field)).unwrap();
    let mut bytes = Vec::new();
    let mut answer = |inputs: &[&str]| {
        let mut stream = |length: &str, seed: &str| {
            bytes.resize(length.parse().unwrap(), 0);
            Xoshiro256::from_seed(hex(seed)).fill_bytes(&mut bytes);
        };
        match *inputs {
            ["empty"] => one(|_| {}),
            ["u8", value] => one(|h| h.write_u8(byte(value))),
            ["u16", value] => one(|h| h.write_u16(hex(value).try_into().unwrap())),
            ["u32", value] => one(|h| h.write_u32(half(value))),
            ["u64", value] => one(|h| h.write_u64(hex(value))),
            ["u128", value] => one(|h| h.write_u128(u128::from_str_radix(value, 16).unwrap())),
            ["usize", value] => one(|h| h.write_usize(hex(value).try_into().unwrap())),
            ["bytes", length, seed] => {
                stream(length, seed);
                one(|h| h.write(&bytes))
            }
            ["terminal", tag, length, seed] => {
                stream(length, seed);
                FixedHasher::hash_terminal(byte(tag), &bytes)
            }
            ["chain", a, length, seed, b, c] => {
                stream(length, seed);
                one(|h| {
                    h.write_u32(half(a));
                    h.write(&bytes);
                    h.write_u8(byte(b));
                    h.write_u64(hex(c));
                })
            }
            _ => panic!("no form of a record: {inputs:?}"),
        }
    };
    let file = VerifiedVectors::parse(ANSWERS).unwrap();
    let mut fields = [""; 7];
    let mut found = String::with_capacity(16);
    for record in file.records() {
        let (frozen, inputs) = record
            .fields_into(&mut fields)
            .unwrap()
            .split_last()
            .unwrap();
        found.clear();
        write!(found, "{:016x}", answer(inputs)).unwrap();
        assert_eq!(found, *frozen, "line {}: {inputs:?}", record.line);
    }
    assert_eq!(file.len(), 2676);
}

/// Every length from 0 to 300, with two inputs for each.
#[test]
fn every_short_length_gives_the_frozen_values() {
    let mut answers = Vec::with_capacity(1806);
    let mut scratch = [0u8; 300];
    for length in 0..=300 {
        for salt in 0..2 {
            let seed = 0x7075_7272_6466_0000 | (length as u64) << 1 | salt;
            let bytes = &mut scratch[..length];
            Xoshiro256::from_seed(seed).fill_bytes(bytes);
            answers.push(one(|h| h.write(bytes)));
            answers.extend([0, 3].map(|tag| FixedHasher::hash_terminal(tag, bytes)));
        }
    }
    assert_eq!(answers.len(), 1806);
    assert_eq!(
        answer_digest(answers.iter().map(|hash| format!("{hash:016x}"))),
        "1d0479fba47a362d81c04e8591f73072b428d4364b0782dc8ee2ffba570a7ab1"
    );
}
