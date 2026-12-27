// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! What the encoder writes, the decoder reads back, at every level, around
//! every window limit and however input and output are split.

use crate::support::{Bits, Random, decode, lines, text};
use thin_rust_deflate::{
    Deflater, GzipDecoder, Inflater, Level, Status, UnfinishedStream, common_prefix_len, deflate,
    gzip, inflate,
};

const SIZES: [usize; 13] = [
    0, 1, 2, 3, 4, 5, 259, 32_767, 32_768, 32_769, 65_535, 65_537, 200_003,
];
const LEVELS: [Level; 4] = [Level::NONE, Level::FASTEST, Level::DEFAULT, Level::BEST];

fn inputs() -> Vec<Vec<u8>> {
    let mut all = vec![vec![0; 100_000]];
    for (seed, size) in (0..).zip(SIZES) {
        all.push(text(size, seed));
        all.push(Random::new(seed).bytes(size));
        all.push(lines(size, seed));
    }
    all
}

#[test]
fn every_level_round_trips_around_the_window_limits() {
    for data in inputs() {
        for level in (0..=9).filter_map(Level::new) {
            let raw = deflate::compress(&data, level);
            assert_eq!(inflate::decompress(&raw).as_ref(), Ok(&data), "{level:?}");
            assert!(deflate::compress_bound(data.len()).is_some_and(|bound| raw.len() <= bound));
            // Stored blocks bound the size of input that does not compress.
            assert!(
                raw.len() <= data.len() + data.len() / 1000 + 16,
                "{level:?}"
            );
        }
        let framed = gzip::compress(&data, Level::DEFAULT);
        assert!(gzip::compress_bound(data.len()).is_some_and(|bound| framed.len() <= bound));
        assert_eq!(gzip::decompress(&framed), Ok(data));
    }
}

#[test]
fn the_output_does_not_depend_on_how_the_input_is_split() {
    let data = [lines(100_000, 7), text(50_000, 8)].concat();
    for level in LEVELS {
        let mut random = Random::new(99);
        let mut deflater = Deflater::new(level);
        let mut out = Vec::new();
        assert_eq!(deflater.restart(), Err(UnfinishedStream));
        let mut rest = data.as_slice();
        while !rest.is_empty() {
            let (part, after) = rest.split_at(random.below(5000).min(rest.len()));
            deflater.write(part, &mut out);
            rest = after;
        }
        assert_eq!(deflater.restart(), Err(UnfinishedStream));
        assert_eq!(
            gzip::append_member(&mut deflater, b"x", &mut out),
            Err(UnfinishedStream)
        );
        deflater.finish(&mut out);
        let len = out.len();
        deflater.finish(&mut out);
        assert_eq!(out.len(), len, "a second finish writes nothing");
        assert_eq!(deflater.total_in(), data.len() as u64);
        assert_eq!(out, deflate::compress(&data, level), "{level:?}");
        assert_eq!(deflater.restart(), Ok(()));
        assert_eq!(deflater.total_in(), 0);
        out.clear();
        deflater.write(&data[..4096], &mut out);
        deflater.finish(&mut out);
        assert_eq!(out, deflate::compress(&data[..4096], level));
    }
}

/// Stored blocks wait for 261 bytes of lookahead. An exact cut leaves the
/// final flag for the empty block that follows it.
#[test]
fn stored_cuts_and_flush_markers_keep_their_bytes() {
    let data = Random::new(9).bytes(65_536);
    let mut encoder = Deflater::new(Level::NONE);
    let mut out = Vec::new();
    encoder.sync_flush(&mut out);
    assert_eq!(
        gzip::append_member(&mut encoder, b"x", &mut out),
        Err(UnfinishedStream)
    );
    let mut expected = Bits::default();
    expected.stored(&[], false);
    encoder.write(&data[..33_028], &mut out);
    assert_eq!(out.len(), 5);
    encoder.write(&data[33_028..33_029], &mut out);
    expected.stored(&data[..32_768], false);
    assert_eq!(out.len(), 32_778);
    encoder.write(&data[33_029..], &mut out);
    encoder.finish(&mut out);
    expected.stored(&data[32_768..], false);
    expected.stored(&[], true);
    assert_eq!(out, expected.finish());
}

#[test]
fn a_member_appends_to_the_previous_output_and_uses_its_own_history() {
    let data = text(40_000, 1);
    let mut encoder = Deflater::try_new(Level::DEFAULT).expect("room for an encoder");
    let mut out = vec![0xab];
    for part in [data.as_slice(), b"", &data[..200]] {
        let start = out.len();
        gzip::try_reserve(&mut out, part.len()).expect("room for a member");
        let capacity = out.capacity();
        assert_eq!(gzip::append_member(&mut encoder, part, &mut out), Ok(()));
        assert_eq!(out.capacity(), capacity);
        assert_eq!(out[start..], gzip::compress(part, Level::DEFAULT));
        assert_eq!(encoder.total_in(), part.len() as u64);
    }
    assert_eq!(out[0], 0xab);
    let plain = [data.as_slice(), &data[..200]].concat();
    assert_eq!(gzip::decompress(&out[1..]), Ok(plain));
}

#[test]
fn an_impossible_reservation_preserves_existing_bytes() {
    let mut out = vec![0xab];
    assert_eq!(deflate::compress_bound(usize::MAX), None);
    assert_eq!(gzip::compress_bound(usize::MAX), None);
    assert!(deflate::try_reserve(&mut out, usize::MAX).is_err());
    assert!(gzip::try_reserve(&mut out, isize::MAX as usize).is_err());
    assert_eq!(out, [0xab]);
}

#[test]
fn a_sync_flush_exposes_what_was_written_and_keeps_the_history() {
    for level in LEVELS {
        let mut deflater = Deflater::new(level);
        let mut inflater = Inflater::new();
        let mut seen = Vec::new();
        let mut packed = Vec::new();
        let first = lines(40_000, 1);
        for part in [first.as_slice(), b"", &first[..500], b"x"] {
            packed.clear();
            seen.clear();
            deflater.write(part, &mut packed);
            deflater.sync_flush(&mut packed);
            assert!(packed.ends_with(&[0, 0, 0xff, 0xff]));
            let progress = inflater.feed_to_vec(&packed, &mut seen);
            assert!(progress.is_ok_and(|p| p.status == Status::NeedsInput));
            assert_eq!(seen, part, "{level:?}");
        }
        packed.clear();
        deflater.finish(&mut packed);
        assert!(inflater.feed_to_vec(&packed, &mut seen).is_ok());
        assert!(inflater.is_done());
    }
}

/// Members, small inputs and small outputs in one stream.
#[test]
fn a_stream_in_random_pieces_decodes_to_the_whole() {
    let data = [text(70_000, 11), lines(40_000, 12)].concat();
    let framed = [
        gzip::compress(&data, Level::DEFAULT),
        gzip::compress(&data[..1000], Level::NONE),
    ]
    .concat();
    let mut random = Random::new(5);
    let mut decoder = GzipDecoder::new();
    let mut out = Vec::new();
    let mut rest = framed.as_slice();
    let mut room = [0; 97];
    loop {
        let take = random.below(14).min(rest.len());
        let room = &mut room[..=random.below(97)];
        let Ok(progress) = decoder.feed(&rest[..take], room) else {
            unreachable!("the stream is valid")
        };
        out.extend_from_slice(&room[..progress.written]);
        rest = &rest[progress.consumed..];
        if rest.is_empty() && progress.status == Status::NeedsInput {
            break;
        }
    }
    assert_eq!(decoder.finish(), Ok(()));
    assert_eq!(decoder.members(), 2);
    assert_eq!(decoder.total_out(), out.len() as u64);
    assert_eq!(out, [data.as_slice(), &data[..1000]].concat());
}

/// A flipped bit gives the same result, value or refusal with its offset,
/// from a slice and one byte at a time.
#[test]
fn a_damaged_stream_gives_one_answer_however_it_is_split() {
    let data = [text(1500, 1), lines(1500, 2), Random::new(3).bytes(300)].concat();
    let mut refused = 0;
    for level in [Level::NONE, Level::FASTEST, Level::BEST] {
        let raw = deflate::compress(&data, level);
        for at in 0..raw.len() {
            let mut damaged = raw.clone();
            damaged[at] ^= 1 << (at % 8);
            refused += usize::from(decode(&damaged).is_err());
        }
    }
    assert!(refused > 100, "{refused}");
}

#[test]
fn a_reset_decoder_starts_over() {
    let packed = deflate::compress(&lines(5000, 3), Level::DEFAULT);
    let mut inflater = Inflater::new();
    let mut out = Vec::new();
    assert!(inflater.feed_to_vec(&[7], &mut out).is_err());
    for _ in 0..2 {
        inflater.reset();
        out.clear();
        assert!(inflater.feed_to_vec(&packed, &mut out).is_ok());
        assert_eq!(out, lines(5000, 3));
        assert_eq!(inflater.total_out(), 5000);
    }
}

/// Every split point of every short length, every window the encoder can
/// compare, and strings over a small alphabet.
#[test]
fn the_common_prefix_is_the_one_of_the_definition() {
    fn check(a: &[u8], b: &[u8]) {
        let expected = a.iter().zip(b).take_while(|(x, y)| x == y).count();
        assert_eq!(common_prefix_len(a, b), expected);
        assert_eq!(common_prefix_len(b, a), expected);
    }
    let mut random = Random::new(1);
    let base = random.bytes(258);
    for len in 0..=base.len() {
        let a = &base[..len];
        for at in (0..len).filter(|at| len <= 40 || at % 13 == len % 13) {
            check(a, &base[..at]);
            for bit in 0..8 {
                let mut b = a.to_vec();
                b[at] ^= 1 << bit;
                check(a, &b);
            }
        }
        check(a, a);
    }
    for _ in 0..2000 {
        let mut string = || -> Vec<u8> {
            let len = random.below(49);
            random.bytes(len).iter().map(|byte| byte % 3).collect()
        };
        check(&string(), &string());
    }
}
