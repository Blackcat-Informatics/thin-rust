// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Time HMAC over short and long messages and PBKDF2 for each iteration.
//!
//! `hmac/one-shot <bytes>` takes in a key of 32 bytes for each message.
//! `hmac/keyed <bytes>` goes on with a state that has the key. `pbkdf2/<count>` derives
//! 32 bytes with that many iterations, and its rate counts iterations. `sha256/block`
//! hashes 55 bytes, one compression, as a measure for them.

#![forbid(unsafe_code)]

use std::time::Duration;

use thin_rust_hmac::{Hmac, hmac, pbkdf2};
use thin_rust_sha2::Sha256;
use thin_rust_testkit::bench::{Bench, Throughput, bench_group, bench_main, black_box};

fn functions(c: &mut Bench) {
    let mut group = c.benchmark_group("hmac");
    group.sample_size(25);
    group.warm_up_time(Duration::from_millis(100));
    group.measurement_time(Duration::from_millis(200));
    let key = [7; 32];
    let mut keyed = Hmac::new(&key);
    for len in [32, 256, 1024, 16_384] {
        let message = vec![5; len];
        group.throughput(Throughput::Bytes(len as u64));
        group.bench_function(format!("one-shot {len}"), |b| {
            b.iter(|| hmac(black_box(&key), black_box(&message)));
        });
        group.bench_function(format!("keyed {len}"), |b| {
            b.iter(|| {
                let state = black_box(&mut keyed);
                state.update(black_box(&message));
                state.finalize_reset()
            });
        });
    }
    group.throughput(Throughput::Elements(1));
    group.bench_function("sha256 one block", |b| {
        b.iter(|| Sha256::digest(black_box(&[5; 55])));
    });
    for count in [1, 5000] {
        group.throughput(Throughput::Elements(u64::from(count)));
        group.bench_function(format!("pbkdf2 {count}"), |b| {
            b.iter(|| {
                let mut out = [0; 32];
                let derived = pbkdf2(black_box(b"password"), &[1; 16], count, &mut out);
                assert_eq!(derived, Ok(()));
                out
            });
        });
    }
    group.finish();
}

bench_group!(benches, functions);
bench_main!(benches);
