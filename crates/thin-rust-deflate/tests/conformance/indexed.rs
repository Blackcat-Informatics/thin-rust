// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Dense parsing, history across chunks and random access inside members.

use core::num::NonZeroUsize;
use thin_rust_deflate::{
    ErrorKind, Level, deflate,
    gzip::{self, ChunkEncoder, GzipIndex},
    inflate,
};

use crate::support::{Random, text};

#[test]
fn three_byte_matches_can_beat_the_lazy_parse() {
    let bytes = b"abcXabcYabcZabcAabcBabcCabcDabcE";
    let dense = deflate::compress_dense(bytes);
    assert!(dense.len() < deflate::compress(bytes, Level::BEST).len());
    assert_eq!(inflate::decompress(&dense).as_deref(), Ok(bytes.as_slice()));
    for input in [
        text(34000, 14),
        Random::new(7).bytes(66000),
        vec![42; 33000],
    ] {
        let stream = deflate::compress_dense(&input);
        assert!(stream.len() <= deflate::compress(&input, Level::BEST).len());
        assert_eq!(inflate::decompress(&stream), Ok(input));
    }
}

#[test]
fn chunk_history_does_not_escape_the_member() {
    let seed = Random::new(55).bytes(16384);
    let repeated = seed.repeat(4);
    let chunk = NonZeroUsize::new(seed.len()).expect("nonempty");
    for level in [Level::DEFAULT, Level::NONE] {
        let mut encoder = ChunkEncoder::new(level, chunk);
        let mut out = Vec::new();
        encoder.compress_into(&repeated, &mut out);
        if level == Level::DEFAULT {
            assert!(out.len() < seed.len() * 2);
        }
        assert_eq!(gzip::decompress(&out).as_deref(), Ok(repeated.as_slice()));
        out.clear();
        encoder.compress_into(&[], &mut out);
        encoder.compress_into(&seed, &mut out);
        assert_eq!(gzip::decompress(&out).as_deref(), Ok(seed.as_slice()));
    }
}

#[test]
fn seek_crosses_blocks_and_members_only_after_validation() {
    let first = text(400_000, 1);
    let second = Random::new(3).bytes(320_000);
    let mut file = gzip::compress(&first, Level::FASTEST);
    file.extend(gzip::compress(&second, Level::NONE));
    let data = [first, second].concat();
    let limit = data.len() as u64;
    let spacing = NonZeroUsize::new(131_072).expect("positive");
    let index = GzipIndex::new(&file, limit, spacing).expect("validated");
    let mut out = [0; 1024];
    for at in [
        0, 131_071, 270_000, 399_985, 560_000, 719_990, 720_000, 720_001,
    ] {
        out.fill(99);
        let expected = &data[at.min(data.len())..(at + out.len()).min(data.len())];
        assert_eq!(index.read_at(at as u64, &mut out), Ok(expected.len()));
        assert_eq!(&out[..expected.len()], expected);
        assert!(out[expected.len()..].iter().all(|&byte| byte == 99));
    }
    let err = GzipIndex::new(&file, limit - 1, spacing).expect_err("over limit");
    assert_eq!(err.kind(), ErrorKind::LimitExceeded { limit: limit - 1 });
    let trailer = file.len() - 8;
    file[trailer] ^= 1;
    let refused = GzipIndex::new(&file, limit, spacing).expect_err("bad trailer");
    assert_eq!(gzip::decompress(&file), Err(refused));
}

#[cfg(all(feature = "std", not(target_family = "wasm")))]
#[test]
fn worker_count_preserves_the_stream_and_partial_reads() {
    let data = text(650_003, 33);
    let size = NonZeroUsize::new(131_072).expect("positive");
    let two = NonZeroUsize::new(2).expect("positive");
    let mut encoder = ChunkEncoder::new(Level::FASTEST, size);
    let mut file = Vec::new();
    encoder.compress_into(&data, &mut file);
    let mut parallel = Vec::new();
    encoder
        .compress_parallel_into(&data, &mut parallel, two)
        .expect("thread available");
    assert_eq!(file, parallel);
    let index = GzipIndex::new(&file, data.len() as u64, size).expect("valid");
    let mut out = vec![0; data.len() - 49];
    let count = index
        .read_parallel_at(23, &mut out, two)
        .expect("thread available");
    assert_eq!(count, out.len());
    assert_eq!(out, &data[23..data.len() - 26]);
}
