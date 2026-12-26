// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Time each operation on 1,024 members.
//!
//! One iteration of `multiset/<operation>` goes over all members. The
//! preimages go to a sink that hashes nothing, so their rows give the cost of
//! this crate alone.

#![forbid(unsafe_code)]

use std::time::Duration;

use thin_rust_frame::Domain;
use thin_rust_multiset::{Multiset256, sorted_preimage_with};
use thin_rust_testkit::bench::{Bench, Throughput, bench_group, bench_main, black_box};

const MEMBERS: u16 = 1024;
const ROWS: Domain = Domain::new(b"example/rows/v1");

/// Ascending members, whose bytes differ in every place.
fn members() -> Vec<[u8; 32]> {
    (0..MEMBERS)
        .map(|at| {
            let word = (u64::from(at) << 54) | 0x002d_9e37_79b9_7f4a;
            let mut member = [0; 32];
            for (part, turn) in member
                .as_chunks_mut::<8>()
                .0
                .iter_mut()
                .zip([0, 13, 29, 47])
            {
                *part = word.rotate_left(turn).to_be_bytes();
            }
            member
        })
        .collect()
}

fn multiset(c: &mut Bench) {
    let members = members();
    let full = Multiset256::from_parts([0xa5; 32], 1 << 100);
    let mut group = c.benchmark_group("multiset");
    group.sample_size(25);
    group.warm_up_time(Duration::from_millis(100));
    group.measurement_time(Duration::from_millis(200));
    group.throughput(Throughput::Elements(u64::from(MEMBERS)));
    group.bench_function("insert", |b| {
        b.iter(|| {
            let mut set = black_box(full);
            for &member in black_box(&members) {
                black_box(set.insert(member)).unwrap_or_default();
            }
            set
        });
    });
    group.bench_function("remove", |b| {
        b.iter(|| {
            let mut set = black_box(full);
            for &member in black_box(&members) {
                black_box(set.remove(member)).unwrap_or_default();
            }
            set
        });
    });
    group.bench_function("combine", |b| {
        b.iter(|| {
            let mut set = black_box(full);
            for &member in black_box(&members) {
                black_box(set.combine(Multiset256::from_parts(member, 3))).unwrap_or_default();
            }
            set
        });
    });
    group.bench_function("accounting_preimage_with", |b| {
        b.iter(|| {
            for _ in 0..MEMBERS {
                black_box(&full).accounting_preimage_with(ROWS, &mut |part| {
                    black_box(part);
                });
            }
        });
    });
    group.bench_function("sorted_preimage_with", |b| {
        b.iter(|| {
            sorted_preimage_with(ROWS, black_box(&members).iter().copied(), &mut |part| {
                black_box(part);
            });
        });
    });
    group.finish();
}

bench_group!(benches, multiset);
bench_main!(benches);
