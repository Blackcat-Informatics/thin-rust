// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Measure compilation, single decisions and set decisions over generated paths.

#![forbid(unsafe_code)]

use std::error::Error;
use std::hint::black_box;
use std::io::{self, Write as _};
use std::time::Instant;

use thin_rust_glob::{CompiledGlob, CompiledGlobSet, Mode};

const SEGMENTS: [&str; 8] = ["src", "lib", "docs", "猫", "main", "x.rs", "y.md", "data"];
const PATTERNS: [&str; 6] = [
    "**/*.rs",
    "src/**",
    "docs/*.md",
    "[a-c]*/**/x.rs",
    "**",
    "*/*/main*",
];

/// 1,000 paths of one to five segments, the same on every run.
fn paths() -> Vec<String> {
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    let mut below = |limit: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
            .to_le_bytes()
            .into_iter()
            .map(usize::from)
            .sum::<usize>()
            % limit
    };
    (0..1_000)
        .map(|_| {
            let length = 1 + below(5);
            let segments: Vec<&str> = (0..length).map(|_| SEGMENTS[below(8)]).collect();
            segments.join("/")
        })
        .collect()
}

/// Print the median, least and greatest nanoseconds of 25 batches of one operation.
#[expect(
    clippy::disallowed_methods,
    reason = "the table is this benchmark's result on standard output"
)]
fn report(
    name: &str,
    mut work: impl FnMut() -> Result<u64, Box<dyn Error>>,
) -> Result<(), Box<dyn Error>> {
    let expected = work()?;
    for _ in 0..20 {
        black_box(work()?);
    }
    let mut times = [0_u128; 25];
    for time in &mut times {
        let start = Instant::now();
        let result = black_box(work()?);
        *time = start.elapsed().as_nanos();
        assert_eq!(result, expected, "{name} is deterministic");
    }
    times.sort_unstable();
    writeln!(
        io::stdout().lock(),
        "{name} {expected} {} {} {}",
        times[12],
        times[0],
        times[24]
    )?;
    Ok(())
}

#[expect(
    clippy::disallowed_methods,
    reason = "the table is this benchmark's result on standard output"
)]
fn main() -> Result<(), Box<dyn Error>> {
    writeln!(
        io::stdout().lock(),
        "operation result median_ns min_ns max_ns"
    )?;
    let paths = paths();
    let mut globs = Vec::new();
    for pattern in PATTERNS {
        globs.push(CompiledGlob::compile(pattern, Mode::Path)?);
    }
    let set = CompiledGlobSet::compile(&PATTERNS, Mode::Path)?;
    report("compile-set-of-6", || {
        let set = CompiledGlobSet::compile(black_box(&PATTERNS), Mode::Path)?;
        Ok(u64::from(
            black_box(set).match_literal("", 100, &mut [0; 6]).is_ok(),
        ))
    })?;
    report("match-6-patterns-1000-paths", || {
        let mut work = 0;
        for path in black_box(&paths) {
            for glob in &globs {
                work += glob.match_literal(path, u64::MAX)?.work;
            }
        }
        Ok(work)
    })?;
    report("match-set-of-6-1000-paths", || {
        let (mut work, mut workspace) = (0, [0; 6]);
        for path in black_box(&paths) {
            work += set.match_literal(path, u64::MAX, &mut workspace)?.work;
        }
        Ok(work)
    })
}
