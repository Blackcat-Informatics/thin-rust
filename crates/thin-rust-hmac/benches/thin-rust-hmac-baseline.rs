// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Time HMAC over short and long messages and PBKDF2 for each iteration.
//!
//! `hmac/one-shot <bytes>` takes in a key of 32 bytes for each message.
//! `hmac/keyed <bytes>` goes on with a state that has the key. `pbkdf2/<count>` derives
//! 32 bytes with that many iterations, and its rate counts iterations. `sha256/block`
//! hashes 55 bytes, one compression, as a measure for them. Each result is checked before
//! its row is timed.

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
    for (len, start) in [
        (32, [0x4d, 0x48, 0xd5, 0x98]),
        (256, [0x99, 0x02, 0xd0, 0xa9]),
        (1024, [0x4b, 0xb8, 0x20, 0x1a]),
        (16_384, [0x7d, 0x5f, 0x6d, 0xc8]),
    ] {
        let message = vec![5; len];
        let code = hmac(&key, &message);
        assert!(code.starts_with(&start));
        keyed.update(&message);
        assert_eq!(keyed.finalize_reset(), code);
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
    assert!(Sha256::digest(&[5; 55]).starts_with(&[0xba, 0x3f, 0x54, 0xa9]));
    group.bench_function("sha256 one block", |b| {
        b.iter(|| Sha256::digest(black_box(&[5; 55])));
    });
    for (count, start) in [
        (1, [0xc6, 0x55, 0x0c, 0x9f]),
        (5000, [0xea, 0xa4, 0xd7, 0x16]),
    ] {
        let derive = || {
            let mut out = [0; 32];
            pbkdf2(black_box(b"password"), &[1; 16], count, &mut out).map(|()| out)
        };
        assert!(derive().is_ok_and(|out| out.starts_with(&start)));
        group.throughput(Throughput::Elements(u64::from(count)));
        group.bench_function(format!("pbkdf2 {count}"), |b| b.iter(derive));
    }
    group.finish();
}

bench_group!(benches, functions);
bench_main!(benches);
