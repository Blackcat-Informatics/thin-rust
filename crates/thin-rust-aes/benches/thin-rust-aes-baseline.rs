// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Time both modes on every backend that this processor can run.
//!
//! A benchmark is named `aes/<mode> <work> <bytes>/<backend>`. `seal` encrypts a
//! buffer in place again and again. `open` copies the ciphertext into the buffer and
//! decrypts it there, so its time holds that copy. `key` expands a key. Before a
//! backend is timed, its results are compared with those of the portable one.

#![forbid(unsafe_code)]

use std::time::Duration;

use thin_rust_aes::{Aes256Gcm, Aes256GcmSiv, Backend};
use thin_rust_testkit::bench::{
    Bench, BenchmarkId, Throughput, bench_group, bench_main, black_box,
};

const BACKENDS: [(Backend, &str); 4] = [
    (Backend::Portable, "portable"),
    (Backend::X86Aesni, "x86-aesni"),
    (Backend::X86Vaes, "x86-vaes"),
    (Backend::Aarch64Aes, "aarch64-aes"),
];

macro_rules! compare {
    ($c:ident, $cipher:ident, $mode:literal) => {
        let mut group = $c.benchmark_group("aes");
        group.sample_size(25);
        group.warm_up_time(Duration::from_millis(100));
        group.measurement_time(Duration::from_millis(200));
        let (key, nonce) = ([7; 32], [1; 12]);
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
            for len in [16, 256, 1400, 16_384] {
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

bench_group!(benches, modes);
bench_main!(benches);
