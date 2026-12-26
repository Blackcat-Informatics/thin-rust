// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Time each path of SHA-1.
//!
//! Each benchmark is one call: `sha1/<path>/<bytes>` on each path the machine
//! runs, `sha1/digest/<bytes>` on the selected path, and `sha1/streamed/<bytes>`
//! through a hasher that absorbs the message in one piece.

#![forbid(unsafe_code)]

use std::time::Duration;

use thin_rust_sha1::{Sha1, Sha1Backend};
use thin_rust_testkit::bench::{
    Bench, BenchmarkId, Throughput, bench_group, bench_main, black_box,
};

fn sha1(c: &mut Bench) {
    let message: Vec<u8> = (0..=u8::MAX).cycle().take(1 << 20).collect();
    let mut group = c.benchmark_group("sha1");
    group.sample_size(25);
    group.warm_up_time(Duration::from_millis(100));
    group.measurement_time(Duration::from_millis(200));
    for len in [32, 64, 256, 1024, 8192, 1 << 20] {
        let input = &message[..len];
        group.throughput(Throughput::Bytes(len as u64));
        for path in Sha1Backend::all_available() {
            group.bench_with_input(BenchmarkId::new(path.name(), len), input, |b, input| {
                b.iter(|| Sha1::digest_with_backend(path, black_box(input)));
            });
        }
        group.bench_with_input(BenchmarkId::new("digest", len), input, |b, input| {
            b.iter(|| Sha1::digest(black_box(input)));
        });
        group.bench_with_input(BenchmarkId::new("streamed", len), input, |b, input| {
            b.iter(|| {
                let mut hasher = Sha1::new();
                hasher.update(black_box(input));
                hasher.finalize()
            });
        });
    }
    group.finish();
}

bench_group!(benches, sha1);
bench_main!(benches);
