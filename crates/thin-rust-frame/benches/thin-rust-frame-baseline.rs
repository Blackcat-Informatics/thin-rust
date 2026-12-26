// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Time the frames.
//!
//! One iteration of `frame/<operation>/<bytes>` frames 64 fields of that
//! length. `frame_le` and `frame_be_labelled` append them to a buffer that has
//! room, and `frame_le_with` hands them to a sink.

#![forbid(unsafe_code)]

use std::time::Duration;

use thin_rust_frame::{frame_be_labelled, frame_le, frame_le_with};
use thin_rust_testkit::bench::{
    Bench, BenchmarkId, Throughput, bench_group, bench_main, black_box,
};

const FIELDS: usize = 64;

fn frame(c: &mut Bench) {
    let text = vec![b'x'; 4096];
    let mut out = Vec::with_capacity(FIELDS * (text.len() + 32));
    let mut group = c.benchmark_group("frame");
    group.sample_size(25);
    group.warm_up_time(Duration::from_millis(100));
    group.measurement_time(Duration::from_millis(200));
    group.throughput(Throughput::Elements(FIELDS as u64));
    for length in [0, 8, 32, 256, 4096] {
        let field = &text[..length];
        group.bench_function(BenchmarkId::new("frame_le", length), |b| {
            b.iter(|| {
                out.clear();
                for _ in 0..FIELDS {
                    frame_le(&mut out, black_box(field));
                }
                black_box(&out);
            });
        });
        group.bench_function(BenchmarkId::new("frame_be_labelled", length), |b| {
            b.iter(|| {
                out.clear();
                for _ in 0..FIELDS {
                    frame_be_labelled(&mut out, black_box("label"), black_box(field));
                }
                black_box(&out);
            });
        });
        group.bench_function(BenchmarkId::new("frame_le_with", length), |b| {
            b.iter(|| {
                for _ in 0..FIELDS {
                    frame_le_with(black_box(field), &mut |part| {
                        black_box(part);
                    });
                }
            });
        });
    }
    group.finish();
}

bench_group!(benches, frame);
bench_main!(benches);
