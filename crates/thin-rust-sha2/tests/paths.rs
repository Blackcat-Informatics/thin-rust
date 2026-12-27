// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Every path against the portable one, streaming against one-shot, and a
//! batch against single messages. The expected values are the digests of the
//! portable one-shot path, which `known_answers.rs` holds to the publications
//! of NIST.

#![forbid(unsafe_code)]

mod support;

use support::{WIDTHS, Width, finish};
use thin_rust_sha2::{
    Digest, PushError, Sha256, Sha256Backend, Sha256Batch, Sha256BatchBackend, Sha512,
    Sha512Backend,
};

/// `len` bytes without a short period.
fn message(len: usize) -> Vec<u8> {
    let mut state = 0x2545_f491_4f6c_dd1d_u64;
    let step = || {
        state = state.wrapping_mul(0x5851_f42d_4c95_7f2d).wrapping_add(1);
        state.to_be_bytes()[0]
    };
    core::iter::repeat_with(step).take(len).collect()
}

fn portable(width: &Width, data: &[u8]) -> Vec<u8> {
    match (width.paths)(data).pop() {
        Some(("portable", digest)) => digest,
        _ => unreachable!("the portable path comes last"),
    }
}

/// Each length of the last block behind zero to three whole blocks, at an
/// address of each alignment.
#[test]
fn every_path_gives_the_portable_digest_at_every_length() {
    let data = message(4 * 128 + 16);
    for width in &WIDTHS {
        for len in 0..4 * width.block_len {
            let input = &data[len % 16..][..len];
            let expected = portable(width, input);
            assert_eq!((width.digest)(input), expected, "{} of {len}", width.name);
            for (path, found) in (width.paths)(input) {
                assert_eq!(found, expected, "{} of {len} on {path}", width.name);
            }
        }
    }
}

#[test]
fn every_split_gives_the_one_shot_digest() {
    let data = message(2 * 128 + 37);
    for width in &WIDTHS {
        let expected = portable(width, &data);
        for (path, mut hasher) in (width.hashers)() {
            for split in 0..=data.len() {
                let (head, tail) = data.split_at(split);
                // A third part that ends in or after the next block.
                let (body, tail) = tail.split_at(tail.len().min(width.block_len + 3));
                for part in [head, &[], body, tail] {
                    hasher.update(part);
                }
                let found = finish(&mut *hasher);
                assert_eq!(found, expected, "{} at {split} on {path}", width.name);
            }
        }
    }
}

#[test]
fn a_clone_a_reset_and_a_longer_buffer_keep_the_message_apart() {
    let mut hasher = Sha512::new();
    hasher.update(b"ab");
    let mut fork = hasher.clone();
    fork.update(b"d");
    hasher.update(b"c");
    assert_eq!(hasher.finalize(), Sha512::digest(b"abc"));

    let mut out = [0xa5; 70];
    assert_eq!(fork.finalize_reset(&mut out), 64);
    assert_eq!(out[..64], Sha512::digest(b"abd"));
    assert_eq!(out[64..], [0xa5; 6]);

    fork.update(b"discarded");
    fork.reset();
    assert_eq!(fork.finalize(), Sha512::digest(b""));
}

#[test]
fn a_checked_finish_preserves_a_short_buffer_and_can_be_retried() {
    let data = message(119);
    for width in &WIDTHS {
        let expected = (width.digest)(&data);
        let len = expected.len();
        for (_, mut hasher) in (width.hashers)() {
            let mut out = [0xa5; 65];
            hasher.update(&data);
            let err = hasher
                .try_finalize_reset(&mut out[..len - 1])
                .expect_err("short output");
            assert_eq!((err.needed, err.available), (len, len - 1));
            assert_eq!(out, [0xa5; 65]);
            assert_eq!(hasher.try_finalize_reset(&mut out), Ok(len));
            assert_eq!(out[..len], expected);
            assert!(out[len..].iter().all(|&byte| byte == 0xa5));
            assert_eq!(hasher.try_finalize_reset(&mut out), Ok(len));
            assert_eq!(out[..len], (width.digest)(b""));
        }
    }
}

#[test]
fn borrowed_groups_keep_order_across_serial_and_parallel_boundaries() {
    let data = message(2048);
    let mut inputs = Vec::new();
    for lengths in [[55; 16], [504; 16], [56; 16], [503; 16]] {
        for (offset, len) in lengths.into_iter().enumerate() {
            inputs.push(&data[offset..offset + len]);
        }
    }
    inputs.extend([
        &data[..1],
        &data[..55],
        &data[..56],
        &data[..503],
        &data[..0],
    ]);
    let mut out = vec![[0xa5; 32]; inputs.len() + 1];
    let short = inputs.len() - 1;
    let err = Sha256::digest_many(&inputs, &mut out[..short]).expect_err("one slot missing");
    assert_eq!((err.needed, err.available), (inputs.len(), short));
    assert!(out.iter().all(|v| *v == [0xa5; 32]));
    assert_eq!(Sha256::digest_many(&[], &mut out), Ok(0));
    assert_eq!(Sha256::digest_many(&inputs, &mut out), Ok(inputs.len()));
    for (input, digest) in inputs.iter().zip(&out) {
        assert_eq!(*digest, Sha256::digest(input));
    }
    assert_eq!(out[inputs.len()], [0xa5; 32]);
}

#[test]
#[should_panic(expected = "range end index 32")]
fn a_short_output_is_refused() {
    Sha256::new().finalize_reset(&mut [0; 31]);
}

/// Every message length, in batches of every count up to a full one, so that
/// messages of all numbers of blocks share a batch.
#[test]
fn a_batch_gives_the_digest_of_each_message_in_order() {
    let data = message(Sha256Batch::MAX_INPUT_LEN);
    let lengths: Vec<usize> = (0..=data.len())
        .map(|at| at * 67 % (data.len() + 1))
        .collect();
    let paths = Sha256BatchBackend::all_available().map(Some).chain([None]);
    for path in paths {
        let mut batch = Sha256Batch::new();
        let mut rest = lengths.as_slice();
        let mut size = 0;
        while !rest.is_empty() {
            let (now, later) = rest.split_at(rest.len().min(size));
            for &len in now {
                let (head, tail) = data[..len].split_at(len / 3);
                assert_eq!(batch.push([head, &[], tail]), Ok(()));
            }
            let (digests, count) = match path {
                Some(path) => batch.finish_reset_with_backend(path).expect("available"),
                None => batch.finish_reset(),
            };
            assert_eq!(count, now.len());
            for (digest, &len) in digests.iter().zip(now) {
                assert_eq!(
                    digest[..],
                    portable(&WIDTHS[1], &data[..len]),
                    "{len} on {path:?}"
                );
            }
            rest = later;
            size = (size + 1) % (Sha256Batch::CAPACITY + 1);
        }
    }
}

#[test]
fn a_refusal_names_its_cause_and_changes_no_accepted_message() {
    let long = [0xc3; Sha256Batch::MAX_INPUT_LEN + 1];
    let too_long = Err(PushError::TooLong {
        limit: Sha256Batch::MAX_INPUT_LEN,
    });
    let full = Err(PushError::Full {
        limit: Sha256Batch::CAPACITY,
    });
    let mut batch = Sha256Batch::new();
    assert!(batch.is_empty());
    assert_eq!(batch.push([b"abc".as_slice()]), Ok(()));
    let (head, tail) = long.split_at(301);
    assert_eq!(batch.push([head, tail]), too_long);
    for held in 1..Sha256Batch::CAPACITY {
        assert_eq!((batch.len(), batch.is_full()), (held, false));
        assert_eq!(batch.push([head, &tail[1..]]), Ok(()));
    }
    assert!(batch.is_full());
    assert_eq!(batch.push([b"full".as_slice()]), full);
    assert_eq!(batch.push([head, tail]), full);
    let (digests, count) = batch.finish_reset();
    // A caller that empties the batch and tries again learns that this
    // message never fits.
    assert!(batch.is_empty());
    assert_eq!(batch.push([head, tail]), too_long);
    assert_eq!(count, Sha256Batch::CAPACITY);
    assert_eq!(digests[0], Sha256::digest(b"abc"));
    assert_eq!(digests[1..], [Sha256::digest(&long[1..]); 15]);
}

/// The features of the processor decide with the `std` feature, and those of
/// the build target without it.
#[test]
fn the_selected_path_follows_the_features_of_the_processor() {
    macro_rules! has {
        ($arch:literal, $detected:ident: $($feature:tt)+) => {{
            #[cfg(all(feature = "std", target_arch = $arch))]
            let has = $(std::arch::$detected!($feature))&&+;
            #[cfg(not(all(feature = "std", target_arch = $arch)))]
            let has = cfg!(target_arch = $arch) $(&& cfg!(target_feature = $feature))+;
            has
        }};
    }
    let little_arm = cfg!(target_endian = "little");
    let sha256 = if has!("x86_64", is_x86_feature_detected: "sha" "sse4.1" "ssse3") {
        Sha256Backend::X86Sha
    } else if little_arm && has!("aarch64", is_aarch64_feature_detected: "sha2") {
        Sha256Backend::Aarch64Sha2
    } else {
        Sha256Backend::Portable
    };
    assert_eq!(Sha256Backend::selected(), sha256);
    let sha512 = if has!("x86_64", is_x86_feature_detected: "avx512f" "avx512vl" "bmi2") {
        Sha512Backend::X86Avx512Vl
    } else if little_arm && has!("aarch64", is_aarch64_feature_detected: "sha3") {
        Sha512Backend::Aarch64Sha512
    } else {
        Sha512Backend::Portable
    };
    assert_eq!(Sha512Backend::selected(), sha512);
    let parallel = has!("x86_64", is_x86_feature_detected: "avx512f" "avx512bw");
    assert_eq!(Sha256Batch::is_parallel(), parallel);
}
