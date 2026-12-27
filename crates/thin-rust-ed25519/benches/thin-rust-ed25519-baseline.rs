// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Time Ed25519 and X25519.
//!
//! `ed25519/<operation>` takes a message of 64 bytes where the operation has
//! one. `ed25519/verify message/<bytes>` takes longer ones.

#![forbid(unsafe_code)]

use std::time::Duration;

use thin_rust_ed25519::{SigningKey, VerifyingKey, x25519};
use thin_rust_testkit::bench::{
    Bench, BenchmarkId, Throughput, bench_group, bench_main, black_box,
};

fn ed25519(c: &mut Bench) {
    let seed = [7; 32];
    let message = vec![0x5a; 1 << 16];
    let short = &message[..64];
    let key = SigningKey::from_bytes(&seed);
    let public = key.verifying_key();
    let signature = key.sign(short);
    let parts = [&short[..16], &short[16..]];
    let prepared = public.prepare();
    let mut base = [0; 32];
    base[0] = 9;
    let other = x25519(&[8; 32], &base);

    // Each timed result is checked here, outside the timed region.
    assert!(VerifyingKey::from_bytes(public.as_bytes()).is_ok());
    assert!(public.verify_strict(short, &signature).is_ok());
    assert_eq!(key.sign_parts(&parts), signature);
    assert!(prepared.verify_strict_parts(&parts, &signature).is_ok());
    assert!(prepared.verify_strict(short, &signature).is_ok());
    assert!(VerifyingKey::verify_encoded_strict(public.as_bytes(), short, &signature).is_ok());
    assert!(public.verify_strict(&message[..63], &signature).is_err());
    let shared = x25519(&seed, &other);
    assert_ne!(shared, [0; 32]);
    assert_eq!(shared, x25519(&[8; 32], &x25519(&seed, &base)));

    let mut group = c.benchmark_group("ed25519");
    group.sample_size(25);
    group.warm_up_time(Duration::from_millis(100));
    group.measurement_time(Duration::from_millis(200));
    group.bench_function("expand", |b| {
        b.iter(|| SigningKey::from_bytes(black_box(&seed)));
    });
    group.bench_function("sign", |b| b.iter(|| key.sign(black_box(short))));
    group.bench_function("sign parts", |b| {
        b.iter(|| key.sign_parts(black_box(&parts)));
    });
    group.bench_function("prepare", |b| b.iter(|| black_box(&public).prepare()));
    group.bench_function("read key", |b| {
        b.iter(|| VerifyingKey::from_bytes(black_box(public.as_bytes())));
    });
    group.bench_function("verify", |b| {
        b.iter(|| public.verify_strict(black_box(short), &signature));
    });
    group.bench_function("verify prepared", |b| {
        b.iter(|| prepared.verify_strict(black_box(short), &signature));
    });
    group.bench_function("verify prepared parts", |b| {
        b.iter(|| prepared.verify_strict_parts(black_box(&parts), &signature));
    });
    group.bench_function("verify encoded", |b| {
        let key = public.as_bytes();
        b.iter(|| VerifyingKey::verify_encoded_strict(black_box(key), short, &signature));
    });
    group.bench_function("x25519", |b| b.iter(|| x25519(black_box(&seed), &other)));
    group.bench_function("x25519 public key", |b| {
        b.iter(|| x25519(black_box(&seed), &base));
    });
    for len in [0, 1024, 1 << 16] {
        let message = &message[..len];
        let signature = key.sign(message);
        assert!(public.verify_strict(message, &signature).is_ok());
        group.throughput(Throughput::Bytes(len as u64));
        group.bench_with_input(
            BenchmarkId::new("verify message", len),
            message,
            |b, message| {
                b.iter(|| public.verify_strict(black_box(message), &signature));
            },
        );
    }
    group.finish();
}

bench_group!(benches, ed25519);
bench_main!(benches);
