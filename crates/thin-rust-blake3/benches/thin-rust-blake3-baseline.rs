// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Time each path of BLAKE3.
//!
//! Each benchmark is one call. A path of `Blake3Backend::all_available` is named
//! by its name, and any other name runs on the selected path:
//!
//! - `blake3/<path>/<bytes>` hashes at once, as do `blake3/hash/<bytes>` and
//!   `blake3/keyed_hash/<bytes>`. `blake3/Hasher/<bytes>` and
//!   `blake3/RecordHasher/<bytes>` take the message in one piece.
//! - `streaming/<path>/<bytes>` makes a `Hasher` on that path, updates it once
//!   and takes the digest.
//! - `output/<path>/<bytes>` reads output from a finished hasher.
//! - `batch-of-<count>/<path>/<bytes>` hashes that many messages of that length,
//!   as does `batch-of-<count>/hash_batch/<bytes>`.

#![forbid(unsafe_code)]

use std::time::Duration;

use thin_rust_blake3::{Blake3Backend, Hash, Streaming, hash, hash_batch, keyed_hash};
use thin_rust_testkit::bench::{
    Bench, BenchmarkGroup, BenchmarkId, Throughput, bench_group, bench_main, black_box,
};

/// Those between one and four chunks, and past four, lie where a path changes
/// from one compression at a time to its lanes.
const LENGTHS: [usize; 16] = [
    64,
    256,
    1024,
    1025,
    1536,
    2048,
    2560,
    2752,
    3072,
    4096,
    5120,
    8192,
    16_384,
    65_536,
    1 << 20,
    16 << 20,
];

fn message(len: usize) -> Vec<u8> {
    (0..=u8::MAX).cycle().take(len).collect()
}

fn group<'c>(c: &'c mut Bench, name: &str) -> BenchmarkGroup<'c> {
    let mut group = c.benchmark_group(name);
    group.sample_size(25);
    group.warm_up_time(Duration::from_millis(100));
    group.measurement_time(Duration::from_millis(200));
    group
}

fn streamed<const BUFFER: usize>(input: &[u8]) -> Hash {
    let mut hasher = Streaming::<BUFFER>::new();
    hasher.update(black_box(input));
    hasher.finalize()
}

fn messages(c: &mut Bench) {
    let message = message(16 << 20);
    let mut group = group(c, "blake3");
    for len in LENGTHS {
        let input = &message[..len];
        group.throughput(Throughput::Bytes(len as u64));
        for path in Blake3Backend::all_available() {
            group.bench_with_input(BenchmarkId::new(path.name(), len), input, |b, input| {
                b.iter(|| path.hash(black_box(input)));
            });
        }
        group.bench_with_input(BenchmarkId::new("hash", len), input, |b, input| {
            b.iter(|| hash(black_box(input)));
        });
        group.bench_with_input(BenchmarkId::new("keyed_hash", len), input, |b, input| {
            b.iter(|| keyed_hash(black_box(&[7; 32]), black_box(input)));
        });
        group.bench_with_input(BenchmarkId::new("Hasher", len), input, |b, input| {
            b.iter(|| streamed::<16384>(input));
        });
        group.bench_with_input(BenchmarkId::new("RecordHasher", len), input, |b, input| {
            b.iter(|| streamed::<1024>(input));
        });
    }
    group.finish();
}

fn streaming(c: &mut Bench) {
    let message = message(4096);
    let mut group = group(c, "streaming");
    for len in [64, 4096] {
        let input = &message[..len];
        group.throughput(Throughput::Bytes(len as u64));
        for path in Blake3Backend::all_available() {
            group.bench_with_input(BenchmarkId::new(path.name(), len), input, |b, input| {
                b.iter(|| {
                    let mut hasher: Option<Streaming<16384>> = path.streaming();
                    hasher
                        .as_mut()
                        .map(|hasher| hasher.update(black_box(input)).finalize())
                });
            });
        }
    }
    group.finish();
}

fn output(c: &mut Bench) {
    let mut out = vec![0; 1 << 20];
    let mut group = group(c, "output");
    for len in [64, 128, 192, 256, 1024, 65_536, 1 << 20] {
        group.throughput(Throughput::Bytes(len as u64));
        for path in Blake3Backend::all_available() {
            let Some(mut hasher) = path.streaming::<1024>() else {
                continue;
            };
            let mut reader = hasher.update(b"abc").finalize_xof();
            group.bench_function(BenchmarkId::new(path.name(), len), |b| {
                b.iter(|| {
                    reader.set_position(0);
                    reader.fill(black_box(&mut out[..len]));
                });
            });
        }
    }
    group.finish();
}

fn batches(c: &mut Bench) {
    let message = message(4096);
    for count in [1, 2, 3, 4, 8, 16] {
        let mut group = group(c, &format!("batch-of-{count}"));
        for len in [32, 200, 1024, 4096] {
            let inputs = vec![&message[..len]; count];
            let mut out = vec![Hash::ZERO; count];
            group.throughput(Throughput::Bytes((count * len) as u64));
            for path in Blake3Backend::all_available() {
                group.bench_function(BenchmarkId::new(path.name(), len), |b| {
                    b.iter(|| path.hash_batch(black_box(&inputs), black_box(&mut out)));
                });
            }
            group.bench_function(BenchmarkId::new("hash_batch", len), |b| {
                b.iter(|| hash_batch(black_box(&inputs), black_box(&mut out)));
            });
        }
        group.finish();
    }
}

struct Workers;

impl thin_rust_blake3::Join for Workers {
    fn join<A: Send, B: Send>(
        &self,
        left: impl FnOnce() -> A + Send,
        right: impl FnOnce() -> B + Send,
    ) -> (A, B) {
        std::thread::scope(|scope| {
            let worker = scope.spawn(right);
            let a = left();
            (
                a,
                worker
                    .join()
                    .unwrap_or_else(|error| std::panic::resume_unwind(error)),
            )
        })
    }
}

fn uneven(c: &mut Bench) {
    let data = message(3 * (1 << 20) + 37);
    let mut group = group(c, "uneven");
    group.throughput(Throughput::Bytes(data.len() as u64));
    let joined = |input: &[u8]| thin_rust_blake3::hash_with_join(input, (2 << 20) + 1, &Workers);
    assert_eq!(joined(&data), hash(&data));
    group.bench_function("serial", |b| b.iter(|| hash(black_box(&data))));
    group.bench_function("one scoped worker", |b| b.iter(|| joined(black_box(&data))));
    group.finish();
}

bench_group!(benches, messages, streaming, output, batches, uneven);
bench_main!(benches);
