// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Time signing, verification, key derivation and key parsing on P-256 and
//! secp256k1, over a message of 32 bytes, and verification and key parsing on
//! P-384 and P-521, with a key and a signature of OpenSSL. Each result is
//! checked before its row is timed.

#![forbid(unsafe_code)]

use std::time::Duration;

use thin_rust_ecdsa::{p256, p384, p521, secp256k1};
use thin_rust_testkit::bench::{Bench, Throughput, bench_group, bench_main, black_box};

#[path = "../tests/support/openssl.rs"]
mod openssl;

macro_rules! verify_only {
    ($group:expr, $curve:ident, $key:expr, $signature:expr) => {
        let encoded = thin_rust_hex::decode($key).expect("hexadecimal digits");
        let public = $curve::VerifyingKey::from_uncompressed(&encoded).expect("a key");
        let der = thin_rust_hex::decode($signature).expect("hexadecimal digits");
        let signature = $curve::Signature::from_der(&der).expect("a signature");
        assert!(public.verify(b"a message", &signature).is_ok());
        $group.bench_function(concat!(stringify!($curve), " verify"), |b| {
            b.iter(|| black_box(&public).verify(black_box(b"a message"), black_box(&signature)));
        });
        $group.bench_function(concat!(stringify!($curve), " parse"), |b| {
            b.iter(|| $curve::VerifyingKey::from_uncompressed(black_box(&encoded)));
        });
    };
}

macro_rules! curve {
    ($group:expr, $curve:ident) => {
        let message = [5; 32];
        let key = $curve::SigningKey::from_bytes(&[7; 32]).expect("7 is below the order");
        let public = key.verifying_key();
        let signature = key.sign(&message);
        assert!(public.verify(&message, &signature).is_ok());
        let encoded = public.to_bytes();
        assert_eq!($curve::VerifyingKey::from_bytes(&encoded), Ok(public));
        $group.bench_function(concat!(stringify!($curve), " sign"), |b| {
            b.iter(|| black_box(&key).sign(black_box(&message)));
        });
        $group.bench_function(concat!(stringify!($curve), " verify"), |b| {
            b.iter(|| black_box(&public).verify(black_box(&message), black_box(&signature)));
        });
        $group.bench_function(concat!(stringify!($curve), " derive"), |b| {
            b.iter(|| black_box(&key).verifying_key());
        });
        $group.bench_function(concat!(stringify!($curve), " parse"), |b| {
            b.iter(|| $curve::VerifyingKey::from_bytes(black_box(&encoded)));
        });
    };
}

fn functions(c: &mut Bench) {
    let mut group = c.benchmark_group("ecdsa");
    group.sample_size(25);
    group.warm_up_time(Duration::from_millis(100));
    group.measurement_time(Duration::from_millis(200));
    group.throughput(Throughput::Elements(1));
    curve!(group, p256);
    curve!(group, secp256k1);
    verify_only!(group, p384, openssl::P384_KEY, openssl::P384_SIGNATURE);
    verify_only!(group, p521, openssl::P521_KEY, openssl::P521_SIGNATURE);
    group.finish();
}

bench_group!(benches, functions);
bench_main!(benches);
