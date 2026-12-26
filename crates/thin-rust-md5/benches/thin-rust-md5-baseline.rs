// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Time MD5.
//!
//! Each benchmark is one digest of a message: `md5/digest/<bytes>` in one
//! call, and `md5/streamed by <part>/<bytes>` through a hasher that takes the
//! message in parts of that many bytes.

#![forbid(unsafe_code)]

use std::time::Duration;

use thin_rust_md5::Md5;
use thin_rust_testkit::bench::{
    Bench, BenchmarkId, Throughput, bench_group, bench_main, black_box,
};

fn md5(c: &mut Bench) {
    let message: Vec<u8> = (0..=u8::MAX).cycle().take(1 << 20).collect();
    let mut group = c.benchmark_group("md5");
    group.sample_size(25);
    group.warm_up_time(Duration::from_millis(100));
    group.measurement_time(Duration::from_millis(200));
    for len in [0, 16, 64, 1024, 4096, 1 << 20] {
        let input = &message[..len];
        group.throughput(Throughput::Bytes(len as u64));
        group.bench_with_input(BenchmarkId::new("digest", len), input, |b, input| {
            b.iter(|| Md5::digest(black_box(input)));
        });
    }
    let input = &message[..4096];
    group.throughput(Throughput::Bytes(4096));
    for part in [1, 7, 64, 100] {
        let id = BenchmarkId::new(format!("streamed by {part}"), input.len());
        group.bench_with_input(id, input, |b, input| {
            b.iter(|| {
                let mut hasher = Md5::new();
                for part in black_box(input).chunks(part) {
                    hasher.update(part);
                }
                hasher.finalize()
            });
        });
    }
    group.finish();
}

bench_group!(benches, md5);
bench_main!(benches);
