// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Time all modes on every backend that this processor can run.
//!
//! A benchmark is named `aes/<mode> <work> <bytes>/<backend>`. `seal` encrypts a
//! buffer in place again and again. `open` copies the ciphertext into the buffer and
//! decrypts it there, so its time holds that copy. `key` expands a key. Before a
//! backend is timed, its results are compared with those of the portable one.

#![forbid(unsafe_code)]

use std::time::Duration;

use thin_rust_aes::{Aes256Cbc, Aes256Gcm, Aes256GcmSiv, Backend};
use thin_rust_testkit::bench::{
    Bench, BenchmarkId, Throughput, bench_group, bench_main, black_box,
};
use thin_rust_testkit::rng::SplitMix64;

const BACKENDS: [(Backend, &str); 4] = [
    (Backend::Portable, "portable"),
    (Backend::X86Aesni, "x86-aesni"),
    (Backend::X86Vaes, "x86-vaes"),
    (Backend::Aarch64Aes, "aarch64-aes"),
];

/// Reproducible public fixtures, drawn before measurement. Each workload
/// uses the same bytes for all backends.
fn sample<const N: usize>(seed: u64) -> [u8; N] {
    let mut rng = SplitMix64::new(seed);
    std::array::from_fn(|_| rng.next_u64().to_le_bytes()[0])
}

macro_rules! compare {
    ($c:ident, $cipher:ident, $mode:literal) => {
        let mut group = $c.benchmark_group("aes");
        group.sample_size(25);
        group.warm_up_time(Duration::from_millis(100));
        group.measurement_time(Duration::from_millis(200));
        let key = sample(0x0047_434d);
        for (backend, name) in BACKENDS {
            let named = $cipher::with_backend(&key, backend);
            let portable = $cipher::with_backend(&key, Backend::Portable);
            let (Ok(cipher), Ok(portable)) = (named, portable) else {
                continue;
            };
            group.throughput(Throughput::Elements(1));
            group.bench_function(BenchmarkId::new(concat!($mode, " key"), name), |b| {
                b.iter(|| $cipher::with_backend(black_box(&key), backend));
            });
            for len in [16, 32, 64, 256, 1400, 16_384] {
                let nonce = sample(len as u64);
                let text: Vec<u8> = (0..=u8::MAX).cycle().take(len).collect();
                let mut sealed = text.clone();
                let tag = portable.encrypt_in_place_detached(&nonce, b"", &mut sealed);
                let mut buffer = text.clone();
                let own = cipher.encrypt_in_place_detached(&nonce, b"", &mut buffer);
                assert_eq!((&own, &buffer), (&tag, &sealed), "{name}: {len} bytes");
                let tag = tag.unwrap_or_default();
                let opened = cipher.decrypt_in_place_detached(&nonce, b"", &mut buffer, &tag);
                assert_eq!((opened, &buffer), (Ok(()), &text), "{name}: {len} bytes");

                group.throughput(Throughput::Bytes(len as u64));
                let id = BenchmarkId::new(format!(concat!($mode, " seal {}"), len), name);
                group.bench_function(id, |b| {
                    b.iter(|| {
                        cipher.encrypt_in_place_detached(&nonce, b"", black_box(&mut buffer))
                    });
                });
                let id = BenchmarkId::new(format!(concat!($mode, " open {}"), len), name);
                group.bench_function(id, |b| {
                    b.iter(|| {
                        buffer.copy_from_slice(black_box(&sealed));
                        cipher.decrypt_in_place_detached(&nonce, b"", &mut buffer, &tag)
                    });
                });
            }
        }
        group.finish();
    };
}

fn modes(c: &mut Bench) {
    compare!(c, Aes256Gcm, "gcm");
    compare!(c, Aes256GcmSiv, "gcm-siv");
}

bench_group!(benches, modes, cbc, fresh);
bench_main!(benches);

/// Decryption can process independent blocks in parallel. Each call transforms the
/// previous output, so neither direction needs a copy.
fn cbc(c: &mut Bench) {
    let mut group = c.benchmark_group("aes");
    group.sample_size(25);
    group.warm_up_time(Duration::from_millis(100));
    group.measurement_time(Duration::from_millis(200));
    let key = sample(0x0043_4243);
    let portable = Aes256Cbc::with_backend(&key, Backend::Portable);
    assert!(portable.is_ok());
    let Ok(portable) = portable else {
        return;
    };
    for (backend, name) in BACKENDS {
        let Ok(cipher) = Aes256Cbc::with_backend(&key, backend) else {
            continue;
        };
        group.throughput(Throughput::Elements(1));
        group.bench_function(BenchmarkId::new("cbc key", name), |b| {
            b.iter(|| Aes256Cbc::with_backend(black_box(&key), backend));
        });
        for len in [16, 32, 64, 128, 144, 192, 208, 256, 272, 16_384] {
            let iv = sample(len as u64);
            let mut buffer: Vec<u8> = (0..=u8::MAX).cycle().take(len).collect();
            let text = buffer.clone();
            let mut reference = text.clone();
            assert_eq!(portable.encrypt_in_place(&iv, &mut reference), Ok(()));
            assert_eq!(cipher.encrypt_in_place(&iv, &mut buffer), Ok(()));
            assert_eq!(buffer, reference);
            assert_eq!(cipher.decrypt_in_place(&iv, &mut buffer), Ok(()));
            assert_eq!(buffer, text);
            group.throughput(Throughput::Bytes(len as u64));
            let id = BenchmarkId::new(format!("cbc encrypt {len}"), name);
            group.bench_function(id, |b| {
                b.iter(|| cipher.encrypt_in_place(&iv, black_box(&mut buffer)));
            });
            let id = BenchmarkId::new(format!("cbc decrypt {len}"), name);
            group.bench_function(id, |b| {
                b.iter(|| cipher.decrypt_in_place(&iv, black_box(&mut buffer)));
            });
        }
    }
    group.finish();
}

/// A caller derives a new key per message. Include expansion and destruction.
fn fresh(c: &mut Bench) {
    let mut group = c.benchmark_group("aes");
    group.sample_size(25);
    group.warm_up_time(Duration::from_millis(100));
    group.measurement_time(Duration::from_millis(200));
    for len in [16, 32, 64, 256, 16_384] {
        let key = sample(0x1000_0000 + len as u64);
        let nonce = sample(len as u64);
        let iv = sample(0x2000_0000 + len as u64);
        let mut buffer = vec![3; len];
        let mut reference = buffer.clone();
        let tag = Aes256Gcm::new(&key).encrypt_in_place_detached(&nonce, &[], &mut reference);
        let own = Aes256Gcm::encrypt_once_detached(&key, &nonce, &[], &mut buffer);
        assert_eq!((own, &buffer), (tag, &reference));
        group.throughput(Throughput::Bytes(len as u64));
        group.bench_function(BenchmarkId::new("fresh gcm new", len), |b| {
            b.iter(|| {
                Aes256Gcm::new(black_box(&key)).encrypt_in_place_detached(
                    &nonce,
                    &[],
                    black_box(&mut buffer),
                )
            });
        });
        group.bench_function(BenchmarkId::new("fresh gcm once", len), |b| {
            b.iter(|| {
                Aes256Gcm::encrypt_once_detached(
                    black_box(&key),
                    &nonce,
                    &[],
                    black_box(&mut buffer),
                )
            });
        });
        group.bench_function(BenchmarkId::new("fresh gcm-siv", len), |b| {
            b.iter(|| {
                Aes256GcmSiv::new(black_box(&key)).encrypt_in_place_detached(
                    &nonce,
                    &[],
                    black_box(&mut buffer),
                )
            });
        });
        if len <= 64 {
            group.bench_function(BenchmarkId::new("fresh cbc", len), |b| {
                b.iter(|| {
                    Aes256Cbc::new(black_box(&key)).encrypt_in_place(&iv, black_box(&mut buffer))
                });
            });
        }
    }
    group.finish();
}
