// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Every path against the portable one, and streaming against one-shot. The
//! expected values are the digests of the portable one-shot path, which
//! `known_answers.rs` holds to the publications of NIST.

#![forbid(unsafe_code)]

use thin_rust_sha1::{OutputTooShort, Sha1, Sha1Backend};

/// `len` bytes without a short period.
fn message(len: usize) -> Vec<u8> {
    (1_u32..)
        .flat_map(|word| word.wrapping_mul(0x9e37_79b9).to_be_bytes())
        .take(len)
        .collect()
}

fn portable(data: &[u8]) -> [u8; 20] {
    match Sha1::digest_with_backend(Sha1Backend::Portable, data) {
        Some(digest) => digest,
        None => unreachable!("the portable path is always available"),
    }
}

/// Each length of the last block behind zero to three whole blocks, at an
/// address of each alignment.
#[test]
fn every_path_gives_the_portable_digest_at_every_length() {
    let data = message(4 * 64 + 16);
    for len in 0..4 * 64 {
        let input = &data[len % 16..][..len];
        let expected = portable(input);
        assert_eq!(Sha1::digest(input), expected, "{len} bytes");
        for path in Sha1Backend::all_available() {
            let found = Sha1::digest_with_backend(path, input);
            assert_eq!(found, Some(expected), "{len} bytes on {}", path.name());
        }
    }
}

#[test]
fn every_split_gives_the_one_shot_digest() {
    let data = message(3 * 64 + 37);
    let expected = portable(&data);
    for path in Sha1Backend::all_available() {
        let mut hasher = Sha1::with_backend(path).expect("available");
        for split in 0..=data.len() {
            let (head, tail) = data.split_at(split);
            // A third part that ends in or after the next block.
            let (body, tail) = tail.split_at(tail.len().min(64 + 3));
            for part in [head, &[], body, tail] {
                hasher.update(part);
            }
            let found = hasher.finalize_reset();
            assert_eq!(found, expected, "split at {split} on {}", path.name());
        }
    }
}

#[test]
fn a_clone_and_a_reset_keep_the_messages_apart() {
    for path in Sha1Backend::all_available() {
        let mut hasher = Sha1::with_backend(path).expect("available");
        hasher.update(b"ab");
        let mut fork = hasher.clone();
        fork.update(b"d");
        hasher.update(b"c");
        assert_eq!(hasher.finalize(), portable(b"abc"));
        assert_eq!(fork.finalize_reset(), portable(b"abd"));

        fork.update(&[0xc3; 70]);
        fork.reset();
        assert_eq!(fork.finalize(), portable(b""));
    }
}

/// Padding at 55 and 56 bytes takes one and two blocks respectively. An
/// empty message between them must start from the initial state.
#[test]
fn batches_keep_order_and_refuse_before_the_first_write() {
    let data = message(65);
    let messages = [
        &data[..55],
        &[],
        &data[..56],
        &data[..64],
        &data[1..],
        &data,
    ];
    let expected = messages.map(portable);
    let sentinel = [0xa5; 20];
    let mut out = [sentinel; 7];
    assert_eq!(
        Sha1::digest_many_into(&messages, &mut out[..5]),
        Err(OutputTooShort {
            needed: 6,
            available: 5
        })
    );
    assert_eq!(out, [sentinel; 7]);
    for &path in Sha1Backend::ALL {
        let result = path.digest_many_into(&messages, &mut out);
        if path.is_available() {
            assert_eq!(result, Some(Ok(())));
            assert_eq!(out[..6], expected);
            assert_eq!(out[6], sentinel);
            out.fill(sentinel);
        } else {
            assert_eq!(result, None);
            assert_eq!(out, [sentinel; 7]);
        }
    }
    assert_eq!(Sha1::digest_many_into(&[], &mut out), Ok(()));
    assert_eq!(out, [sentinel; 7]);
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
    let expected = if has!("x86_64", is_x86_feature_detected: "sha" "sse4.1" "ssse3") {
        Sha1Backend::X86Sha
    } else if cfg!(target_endian = "little") && has!("aarch64", is_aarch64_feature_detected: "sha2")
    {
        Sha1Backend::Aarch64Sha1
    } else {
        Sha1Backend::Portable
    };
    assert_eq!(Sha1Backend::selected(), expected);
}
