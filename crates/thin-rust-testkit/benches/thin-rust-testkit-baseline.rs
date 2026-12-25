// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The parts of the crate that a large suite repeats, timed by its own
//! benchmark module.

#![forbid(unsafe_code)]
#![expect(clippy::expect_used, reason = "a wrong fixture ends the program")]

use thin_rust_testkit::bench::{Bench, Throughput, bench_group, bench_main, black_box};
use thin_rust_testkit::exact::Rational;
use thin_rust_testkit::prop::{Config, Runner, any, collection};
use thin_rust_testkit::rng::{SplitMix64, xoshiro256_bytes};
use thin_rust_testkit::text::hex_dump;
use thin_rust_testkit::vectors::{Recorder, VectorFile};

const BYTES: usize = 65_536;
const RECORDS: u64 = 4_096;

fn property(c: &mut Bench) {
    let mut group = c.benchmark_group("prop");
    let bytes = collection::vec(any::<u8>(), 0..32);
    let cases = Config::default().cases;
    group.throughput(Throughput::Elements(cases.into()));
    group.bench_function("passing_vec_u8", |b| {
        b.iter(|| {
            Runner::with_seed(Config::default(), "passing", 1)
                .run(&bytes, |items| {
                    black_box(items);
                    Ok(())
                })
                .expect("the property holds")
        });
    });
    group.finish();
}

fn oracle(c: &mut Bench) {
    let mut group = c.benchmark_group("exact");
    group.bench_function("parse_and_round_to_f64", |b| {
        b.iter(|| Rational::parse(black_box("12345.678901")).map(|value| value.to_f64()));
    });
    group.finish();
}

fn replay(c: &mut Bench) {
    let mut stream = SplitMix64::new(1);
    let mut recorder = Recorder::new();
    for _ in 0..RECORDS {
        let word = stream.next_u64();
        recorder
            .record(&[word.to_string(), format!("{word:016x}")])
            .expect("a record");
    }
    let file = recorder.render();
    let mut group = c.benchmark_group("vectors");
    group.throughput(Throughput::Bytes(file.len() as u64));
    group.bench_function("parse", |b| {
        b.iter(|| {
            VectorFile::parse(black_box(&file))
                .expect("a whole file")
                .records()
                .len()
        });
    });
    group.finish();
}

fn dump(c: &mut Bench) {
    let bytes = xoshiro256_bytes(BYTES, 1);
    let mut group = c.benchmark_group("text");
    group.throughput(Throughput::Bytes(BYTES as u64));
    group.bench_function("hex_dump", |b| b.iter(|| hex_dump(black_box(&bytes))));
    group.finish();
}

bench_group!(benches, property, oracle, replay, dump);
bench_main!(benches);
