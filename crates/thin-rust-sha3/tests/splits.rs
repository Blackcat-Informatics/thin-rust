// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The digest and the output stream do not depend on how the message is given
//! or how the output is asked for: every split of the lengths around the ends
//! of three blocks. The published answers are in `known_answers.rs`.

#![forbid(unsafe_code)]

use thin_rust_sha3::{Sha3, Shake};

/// Bytes with no period short enough to hide a buffering error.
fn message(len: usize) -> Vec<u8> {
    (0..len)
        .map(|i| (i * 31 + i / 251).to_le_bytes()[0])
        .collect()
}

fn hasher_splits<const OUT: usize>() {
    let rate = Sha3::<OUT>::BLOCK_LEN;
    let data = message(3 * rate + 3);
    let mut reused = Sha3::<OUT>::new();
    for len in [0, 1, rate - 1, rate, rate + 1, 2 * rate, data.len()] {
        let data = &data[..len];
        let expected = Sha3::<OUT>::digest(data);
        reused.update(data);
        assert_eq!(reused.finalize_reset(), expected);
        for split in 0..=len {
            let mut hasher = Sha3::<OUT>::new();
            hasher.update(&data[..split]);
            hasher.update(&[]);
            let mut snapshot = hasher.clone();
            hasher.update(&data[split..]);
            assert_eq!(hasher.finalize(), expected, "{len} bytes split at {split}");
            snapshot.update(&data[split..]);
            assert_eq!(snapshot.finalize(), expected, "clone at {split} of {len}");
        }
    }
}

#[test]
fn a_hasher_gives_the_one_shot_digest_at_every_split() {
    hasher_splits::<28>();
    hasher_splits::<32>();
    hasher_splits::<48>();
    hasher_splits::<64>();
}

fn sponge_splits<const SECURITY: usize>() {
    let rate = Shake::<SECURITY>::BLOCK_LEN;
    let data = message(3 * rate + 3);
    let mut reused = Shake::<SECURITY>::new();
    for len in [0, 1, rate - 1, rate, rate + 1, 2 * rate, data.len()] {
        let data = &data[..len];
        let mut reference = Shake::<SECURITY>::new();
        reference.update(data);
        let mut stream = [0; 512];
        reference.finalize().squeeze(&mut stream);
        for size in [0, 1, rate - 1, rate, rate + 1, 2 * rate + 7] {
            reused.update(data);
            let mut bytes = [0xa5; 512];
            let end = 1 + size;
            reused.finalize_into_reset(&mut bytes[1..end]);
            assert_eq!(bytes[1..end], stream[..size]);
            assert_eq!((bytes[0], bytes[end]), (0xa5, 0xa5));
        }
        let mut expected = [0; 64];
        Shake::<SECURITY>::digest(data, &mut expected);
        for split in 0..=len {
            let mut sponge = Shake::<SECURITY>::new();
            sponge.update(&data[..split]);
            let mut snapshot = sponge.clone();
            sponge.update(&data[split..]);
            snapshot.update(&data[split..]);
            for sponge in [sponge, snapshot] {
                let mut out = [0; 64];
                sponge.finalize().squeeze(&mut out);
                assert_eq!(out, expected, "{len} bytes split at {split}");
            }
        }
    }
}

#[test]
fn a_sponge_gives_the_one_shot_output_at_every_split() {
    sponge_splits::<128>();
    sponge_splits::<256>();
}

/// Every pair of calls, at each place of the first three blocks, then a clone
/// of the reader and runs of calls of one length.
fn reader_splits<const SECURITY: usize>() {
    let rate = Shake::<SECURITY>::BLOCK_LEN;
    let mut expected = vec![0; 3 * rate + 17];
    Shake::<SECURITY>::digest(b"abc", &mut expected);
    let mut sponge = Shake::<SECURITY>::new();
    sponge.update(b"abc");
    let start = sponge.finalize();

    for split in 0..=expected.len() {
        let mut reader = start.clone();
        let mut out = vec![0; expected.len()];
        reader.squeeze(&mut []);
        reader.squeeze(&mut out[..split]);
        reader.squeeze(&mut []);
        let mut snapshot = reader.clone();
        reader.squeeze(&mut out[split..]);
        assert_eq!(out, expected, "output split at {split}");
        out[split..].fill(0);
        snapshot.squeeze(&mut out[split..]);
        assert_eq!(out, expected, "reader cloned at {split}");
    }

    for step in [1, 3, 7, 8, 9, 17, 128, rate - 1, rate, rate + 1] {
        let mut reader = start.clone();
        let mut out = vec![0; expected.len()];
        for part in out.chunks_mut(step) {
            reader.squeeze(part);
        }
        assert_eq!(out, expected, "calls of {step} bytes");
    }
}

#[test]
fn a_reader_gives_the_same_stream_however_it_is_read() {
    reader_splits::<128>();
    reader_splits::<256>();
}
