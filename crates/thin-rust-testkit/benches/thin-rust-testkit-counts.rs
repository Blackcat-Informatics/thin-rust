// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Single-thread allocation and instruction windows over prepared workloads.
#![forbid(unsafe_code)]
#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "invalid measurements must stop the bench"
)]

use std::hint::black_box;
use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow};
use thin_rust_testkit::bench::{
    Estimates,
    counter::{CountRows, CountWindow, run_prepared_count_rows},
};
use thin_rust_testkit::exact::Rational;
use thin_rust_testkit::harness::{self, Arguments, Format, Trial};
use thin_rust_testkit::prop::{Config, Runner, collection};
use thin_rust_testkit::snapshot::{Settings, Storage};
use thin_rust_testkit::vectors::{Recorder, VerifiedVectors};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

fn row(name: &str, size: usize, measure: &CountWindow<'_>) -> (u64, String) {
    match name {
        "snapshot" => {
            let expected = vec![42; size];
            let actual = expected.clone();
            let settings = Settings::new("blob", Storage::Resident(&expected));
            measure(Box::new(|| {
                settings.check(black_box(&actual)).expect("match");
                actual.len() as u64
            }))
        }
        "harness" => {
            let cases = (0..size)
                .map(|i| Trial::test(format!("case_{i:04}"), || Ok(())))
                .collect();
            let args = Arguments {
                test_threads: Some(1),
                format: Format::Terse,
                ..Arguments::default()
            };
            measure(Box::new(|| {
                harness::run(&args, cases, &mut std::io::sink())
                    .expect("run")
                    .passed as u64
            }))
        }
        "vectors" => {
            let mut records = Recorder::new();
            for _ in 0..size {
                records.record(&["alpha", "beta"]).expect("record");
            }
            let text = records.render();
            measure(Box::new(|| {
                VerifiedVectors::parse(black_box(&text))
                    .expect("valid digest")
                    .records()
                    .flat_map(|record| record.fields())
                    .map(|s| s.len() as u64)
                    .sum()
            }))
        }
        "estimates" => {
            let estimates = Estimates::from_samples(vec![7.; 100], 1, None, 1);
            let mut output = String::with_capacity(4096);
            measure(Box::new(|| {
                estimates
                    .write_json_into(&mut output)
                    .expect("finite samples");
                black_box(&output).len() as u64
            }))
        }
        "decimal" => measure(Box::new(|| {
            Rational::parse(black_box("12345.678901"))
                .expect("valid input")
                .to_f64()
                .to_bits()
        })),
        "bytes" => {
            let runner = Runner::with_seed(Config::default(), "passing", 1)
                .with_retained_draw_bytes(128 * 1024);
            let strategy = collection::bytes(size);
            measure(Box::new(|| {
                let sum = std::cell::Cell::new(0);
                runner
                    .run_bytes(&strategy, |bytes| {
                        sum.set(sum.get() + black_box(bytes).len() as u64);
                        Ok(())
                    })
                    .expect("passing cases");
                sum.get()
            }))
        }
        _ => panic!("unknown row {name}"),
    }
}

fn main() {
    run_prepared_count_rows(
        &CountRows {
            bench: "testkit",
            rows: &[
                "snapshot",
                "harness",
                "vectors",
                "estimates",
                "decimal",
                "bytes",
            ],
            size: ("THIN_TESTKIT_SIZE", 4096),
            samples: "THIN_TESTKIT_SAMPLES",
        },
        &row,
        &|work| {
            let window = CurrentThreadWindow::open();
            let witness = work();
            let sample = window.close_detailed();
            (witness, format!("{sample:?}"))
        },
    );
}
