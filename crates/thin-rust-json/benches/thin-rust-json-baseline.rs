// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Compare three ways to render the same document, reusing output storage.
#![forbid(unsafe_code)]

use std::{
    hint::black_box,
    io::{self, Write as _},
    time::Instant,
};
use thin_rust_json::{Error, Options, format_into};

const INPUT: &str = r#"{"z":[3,2,1],"a":{"status":"ok","count":-0.012e+4}}"#;

fn elapsed(out: &mut String, options: Options<'_>, count: u32) -> Result<f64, Error> {
    let start = Instant::now();
    for _ in 0..count {
        out.clear();
        format_into(black_box(INPUT), options, out)?;
        black_box(&out);
    }
    Ok(start.elapsed().as_secs_f64() * 1e9)
}

#[expect(
    clippy::disallowed_methods,
    reason = "the table is this benchmark's result on standard output"
)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut dest = String::with_capacity(128);
    let mut stdout = io::stdout().lock();
    for (options, expected) in [
        (
            Options::default(),
            "{\n  \"z\": [\n    3,\n    2,\n    1\n  ],\n  \"a\": {\n    \"status\": \"ok\",\n    \"count\": -0.012e+4\n  }\n}",
        ),
        (
            Options::sorted(),
            "{\n  \"a\": {\n    \"count\": -0.012e+4,\n    \"status\": \"ok\"\n  },\n  \"z\": [\n    3,\n    2,\n    1\n  ]\n}",
        ),
        (Options::exact(), INPUT),
    ] {
        let mut calls = 1;
        while elapsed(&mut dest, options, calls)? < 4e6 {
            calls *= 2;
        }
        let mut samples = [0.0; 25];
        for sample in &mut samples {
            *sample = elapsed(&mut dest, options, calls)? / f64::from(calls);
            assert_eq!(dest, expected);
        }
        samples.sort_by(f64::total_cmp);
        writeln!(
            stdout,
            "{:?} {} bytes {calls} calls per batch, ns per call median {:.2} range {:.2} to {:.2}",
            options.mode,
            INPUT.len(),
            samples[12],
            samples[0],
            samples[24]
        )?;
        writeln!(stdout, "{samples:.2?}")?;
    }
    Ok(())
}
