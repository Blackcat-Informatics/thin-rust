// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Time the hasher beside the default hasher of the standard library.
//!
//! Each benchmark takes 1,024 keys and is named `fixed-hash/<work>/<hasher>`. The
//! rows of the crate name the form of the AES round in the build: `selected` with
//! the `std` feature, `tables` without it, and `instructions` where the build
//! target states them. Two builds compare a kernel with the tables.
//! `hash` makes one hash of each key, and `find` looks each key up in a map that
//! holds it. The keys are names of 26 bytes, whole numbers that count up, and
//! triples of numbers.

#![forbid(unsafe_code)]

use std::collections::HashMap;
use std::hash::{BuildHasher, Hash, RandomState};
use std::time::Duration;

use thin_rust_fixed_hash::{FixedHasher, FixedState};
use thin_rust_testkit::bench::{
    Bench, BenchmarkId, Throughput, bench_group, bench_main, black_box,
};

const KEYS: u32 = 1024;

const FORM: &str = if cfg!(target_feature = "aes") {
    "instructions"
} else if cfg!(feature = "std") {
    "selected"
} else {
    "tables"
};

fn compare<K: Hash + Eq + Clone, S: BuildHasher + Default>(
    c: &mut Bench,
    hasher: &str,
    kind: &str,
    keys: &[K],
) {
    let state = S::default();
    let map: HashMap<K, u32, S> = keys.iter().cloned().zip(0..).collect();
    let mut group = c.benchmark_group("fixed-hash");
    group.sample_size(25);
    group.warm_up_time(Duration::from_millis(100));
    group.measurement_time(Duration::from_millis(200));
    group.throughput(Throughput::Elements(KEYS.into()));
    group.bench_function(BenchmarkId::new(format!("hash {kind}"), hasher), |b| {
        b.iter(|| {
            keys.iter()
                .fold(0, |all, key| all ^ state.hash_one(black_box(key)))
        });
    });
    group.bench_function(BenchmarkId::new(format!("find {kind}"), hasher), |b| {
        b.iter(|| {
            keys.iter()
                .filter_map(|key| map.get(black_box(key)))
                .fold(0, |all, value| all ^ value)
        });
    });
    group.finish();
}

fn hashers(c: &mut Bench) {
    let names: Vec<String> = (0..KEYS)
        .map(|n| format!("http://example.org/i/{n:05}"))
        .collect();
    let numbers: Vec<u64> = (0..KEYS.into()).collect();
    let triples: Vec<(u32, u32, u32)> = (0..KEYS).map(|n| (n / 16, n % 7, n)).collect();
    compare::<_, FixedState>(c, FORM, "names", &names);
    compare::<_, RandomState>(c, "standard", "names", &names);
    compare::<_, FixedState>(c, FORM, "numbers", &numbers);
    compare::<_, RandomState>(c, "standard", "numbers", &numbers);
    compare::<_, FixedState>(c, FORM, "triples", &triples);
    compare::<_, RandomState>(c, "standard", "triples", &triples);

    let mut group = c.benchmark_group("fixed-hash");
    group.sample_size(25);
    group.warm_up_time(Duration::from_millis(100));
    group.measurement_time(Duration::from_millis(200));
    let bytes: Vec<u8> = (0..=u8::MAX).cycle().take(4096).collect();
    for len in [16, 26, 64, 256, 4096] {
        let key = &bytes[..len];
        group.throughput(Throughput::Bytes(len as u64));
        group.bench_with_input(
            BenchmarkId::new(format!("whole key {len}"), FORM),
            key,
            |b, key| {
                b.iter(|| FixedHasher::hash_terminal(0, black_box(key)));
            },
        );
    }
    group.finish();
}

bench_group!(benches, hashers);
bench_main!(benches);
