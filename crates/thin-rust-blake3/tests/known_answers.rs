// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Published and stored answers, on every path this host runs.
//!
//! The published ones are the official vectors in `support/official.rs`. The
//! stored ones are identities that `PurRDF` keeps in its records and freezes in
//! its own tests. They hold this crate to the bytes already written.

#![forbid(unsafe_code)]

mod support;

use std::fmt::Write as _;

use support::counted;
use support::official::{CASES, CONTEXT, KEY};
use thin_rust_blake3::{
    Blake3Backend, DeriveKeyContext, Hash, Hasher, Join, MAX_BATCH_MESSAGE, OutputReader,
    RecordHasher, derive_key, derive_key_xof, hash, hash_batch, hash_with_join, hash_xof,
    keyed_hash, keyed_hash_batch, keyed_hash_xof,
};

/// The bytes of output that each vector gives.
const OUTPUT: usize = 131;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        assert!(write!(text, "{byte:02x}").is_ok());
        text
    })
}

/// The digits of the digest, which starts the output.
fn digest(output: &str) -> &str {
    output.split_at(64).0
}

fn output(mut reader: OutputReader) -> String {
    let mut out = [0; OUTPUT];
    reader.fill(&mut out);
    hex(&out)
}

#[test]
fn one_shot_functions_give_the_official_output() {
    let data = counted(102_400);
    let context = DeriveKeyContext::new(CONTEXT);
    for case in &CASES {
        let input = &data[..case.len];
        assert_eq!(hex(hash(input).as_bytes()), digest(case.hash));
        assert_eq!(
            hex(keyed_hash(KEY, input).as_bytes()),
            digest(case.keyed_hash)
        );
        assert_eq!(hex(&derive_key(CONTEXT, input)), digest(case.derive_key));
        assert_eq!(hex(&context.derive(input)), digest(case.derive_key));

        let mut out = [0; OUTPUT];
        hash_xof(input, &mut out);
        assert_eq!(hex(&out), case.hash);
        keyed_hash_xof(KEY, input, &mut out);
        assert_eq!(hex(&out), case.keyed_hash);
        derive_key_xof(CONTEXT, input, &mut out);
        assert_eq!(hex(&out), case.derive_key);
    }
}

#[test]
fn every_path_gives_the_official_output() {
    let data = counted(102_400);
    for path in Blake3Backend::all_available() {
        for case in &CASES {
            let input = &data[..case.len];
            let at = format!("{} bytes on {}", case.len, path.name());
            let one_shot = path.hash(input).expect("available");
            assert_eq!(hex(one_shot.as_bytes()), digest(case.hash), "{at}");

            let mut plain: Hasher = path.streaming().expect("available");
            let mut keyed: Hasher = path.keyed_streaming(KEY).expect("available");
            let mut derived: Hasher = path.derive_key_streaming(CONTEXT).expect("available");
            plain.update(input);
            keyed.update(input);
            derived.update(input);
            assert_eq!(output(plain.finalize_xof()), case.hash, "{at}");
            assert_eq!(output(keyed.finalize_xof()), case.keyed_hash, "{at}");
            assert_eq!(output(derived.finalize_xof()), case.derive_key, "{at}");
        }
    }
}

#[test]
fn hashers_in_parts_give_the_official_output() {
    let data = counted(102_400);
    for case in &CASES {
        let input = &data[..case.len];
        let mut plain = Hasher::new();
        let mut keyed = RecordHasher::new_keyed(KEY);
        let mut derived = RecordHasher::new_derive_key(CONTEXT);
        for part in input.chunks(1021) {
            plain.update(part);
            keyed.update(part);
            derived.update(part);
        }
        assert_eq!(output(plain.finalize_xof()), case.hash);
        assert_eq!(output(keyed.finalize_xof()), case.keyed_hash);
        assert_eq!(output(derived.finalize_xof()), case.derive_key);
    }
}

#[test]
fn batches_give_the_official_digests() {
    let data = counted(MAX_BATCH_MESSAGE);
    let cases: Vec<_> = CASES
        .iter()
        .filter(|case| case.len <= MAX_BATCH_MESSAGE)
        .collect();
    let inputs: Vec<_> = cases.iter().map(|case| &data[..case.len]).collect();
    let context = DeriveKeyContext::new(CONTEXT);
    let mut out = vec![Hash::ZERO; inputs.len()];
    let check = |out: &[Hash], expected: fn(&support::official::Case) -> &'static str| {
        for (hash, case) in out.iter().zip(&cases) {
            assert_eq!(hex(hash.as_bytes()), digest(expected(case)));
        }
    };
    hash_batch(&inputs, &mut out).expect("every message fits");
    check(&out, |case| case.hash);
    keyed_hash_batch(KEY, &inputs, &mut out).expect("every message fits");
    check(&out, |case| case.keyed_hash);
    context
        .derive_batch(&inputs, &mut out)
        .expect("every message fits");
    check(&out, |case| case.derive_key);
}

/// Content identities of byte `i % 251` around the length at which `PurRDF`
/// hashes in parallel, and of one mebibyte.
const STORED_CONTENT: [(usize, &str); 4] = [
    (
        131_071,
        "de433db299ce5940eb72f08f509f90fa93e8b8c38e26c927310b4f8b98e2f33c",
    ),
    (
        131_072,
        "306baba93b1a393cbd35172837c98b0f59a41f64e1b2682ae102d8b2534b9e1c",
    ),
    (
        131_073,
        "f837d4254d24ba3d50fe3743d46e4af6db5f5d6ab0469197d94e7ba1e906c4d8",
    ),
    (
        1_048_576,
        "74cb441fd087764ca9c3694da742ebe30cbeb3060a17009ca81825c7a8d10343",
    ),
];

struct InTurn;

impl Join for InTurn {
    fn join<A: Send, B: Send>(
        &self,
        left: impl FnOnce() -> A + Send,
        right: impl FnOnce() -> B + Send,
    ) -> (A, B) {
        (left(), right())
    }
}

#[test]
fn stored_content_identities_are_reproduced() {
    let data = counted(1 << 20);
    for (len, expected) in STORED_CONTENT {
        let input = &data[..len];
        for path in Blake3Backend::all_available() {
            let digest = path.hash(input).expect("available");
            assert_eq!(hex(digest.as_bytes()), expected, "{}", path.name());
        }
        let joined = hash_with_join(input, 1 << 16, &InTurn);
        assert_eq!(hex(joined.as_bytes()), expected);
        let mut hasher = Hasher::new();
        for part in input.chunks(40_000) {
            hasher.update(part);
        }
        assert_eq!(hex(hasher.finalize().as_bytes()), expected);
    }
}

/// Record identities: the kind, the length of the file so far, and each field
/// behind a zero byte.
#[test]
fn stored_record_identities_are_reproduced() {
    for (kind, len, field, expected) in [
        (
            "assertion",
            64_u64,
            "a claim",
            "d7ae440a2e99766f7638bf12172cc52e7d5e67f856b2598a59a1dc0b0ebc4dcb",
        ),
        (
            "toolcall",
            128,
            "a tool",
            "d71edf30dc01bf295ca5535872be281ff771e1dd039358c1e97bd0460428779d",
        ),
    ] {
        let mut hasher = RecordHasher::new();
        hasher.update(kind.as_bytes()).update(&len.to_le_bytes());
        for field in [field, "2026-01-01T00:00:00Z"] {
            hasher.update(&[0]).update(field.as_bytes());
        }
        assert_eq!(hex(hasher.finalize().as_bytes()), expected);
    }
}
