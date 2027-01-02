// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Time the encoder, the decoders and the prefix comparison.
//!
//! Prints one line for each operation, input and length: the length of the
//! compressed form, the median, the least and the greatest nanoseconds of one
//! call over the batches, and the megabytes of plain data per second at the
//! median.

#![forbid(unsafe_code)]

use std::hint::black_box;
use std::io::{self, Write as _};
use std::time::Instant;

use thin_rust_deflate::{Deflater, GzipDecoder, Inflater, Level, Status, common_prefix_len, gzip};

const BATCHES: usize = 25;
const LENGTHS: [u32; 3] = [512, 4096, 1 << 20];

/// One operation over `len` plain bytes that take `packed` compressed ones.
struct Case<'a> {
    name: &'a str,
    kind: &'a str,
    len: u32,
    packed: usize,
}

impl Case<'_> {
    /// Times 25 batches of calls. A batch has the number of calls that take
    /// 4 ms, estimated from a warm-up of 20 ms.
    #[expect(
        clippy::disallowed_methods,
        reason = "the table is this benchmark's result on standard output"
    )]
    fn run(&self, mut call: impl FnMut()) -> io::Result<()> {
        let warm = Instant::now();
        let mut calls = 0_u32;
        while warm.elapsed().as_millis() < 20 {
            call();
            calls += 1;
        }
        let calls = calls.div_ceil(5);
        let mut nanoseconds = Vec::with_capacity(BATCHES);
        while nanoseconds.len() < BATCHES {
            let start = Instant::now();
            for _ in 0..calls {
                call();
            }
            nanoseconds.push(start.elapsed().as_secs_f64() * 1e9 / f64::from(calls));
        }
        nanoseconds.sort_by(f64::total_cmp);
        let Self {
            name,
            kind,
            len,
            packed,
        } = self;
        let median = nanoseconds[BATCHES / 2];
        let (least, greatest) = (nanoseconds[0], nanoseconds[BATCHES - 1]);
        let rate = f64::from(*len) * 1e3 / median;
        writeln!(
            io::stdout(),
            "{name:<18} {kind:<6} {len:>8} {packed:>8} {median:>12.1} {least:>12.1} {greatest:>12.1} {rate:>7.0}"
        )
    }
}

/// The next value of a 64-bit linear congruential generator.
fn random(state: &mut u64) -> usize {
    *state = state.wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(1);
    usize::try_from(*state >> 33).unwrap_or_default()
}

/// Words of a small vocabulary in random order, lines that differ in a
/// counter, and random bytes.
fn inputs(len: usize) -> [(&'static str, Vec<u8>); 3] {
    const WORDS: [&str; 16] = [
        "the",
        "subject",
        "predicate",
        "object",
        "graph",
        "literal",
        "of",
        "and",
        "a",
        "resource",
        "language",
        "datatype",
        "blank",
        "node",
        "triple",
        "quad",
    ];
    let mut state = 0x7E57;
    let mut words = Vec::new();
    while words.len() < len {
        words.extend_from_slice(WORDS[random(&mut state) % 16].as_bytes());
        words.push(b' ');
    }
    let mut lines = Vec::new();
    for n in 0..=len / 40 {
        let line = format!(
            "<http://example.org/s{}> <http://example.org/p> \"v{n}\" .\n",
            n % 997
        );
        lines.extend_from_slice(line.as_bytes());
    }
    let mut noise = Vec::new();
    while noise.len() < len {
        noise.push(random(&mut state).to_le_bytes()[0]);
    }
    [("words", words), ("lines", lines), ("noise", noise)].map(|(kind, mut data)| {
        data.truncate(len);
        (kind, data)
    })
}

#[expect(
    clippy::disallowed_methods,
    reason = "the table is this benchmark's result on standard output"
)]
fn main() -> io::Result<()> {
    writeln!(
        io::stdout(),
        "{:<18} {:<6} {:>8} {:>8} {:>12} {:>12} {:>12} {:>7}",
        "operation",
        "input",
        "bytes",
        "packed",
        "median ns",
        "least ns",
        "greatest ns",
        "MB/s"
    )?;
    for len in LENGTHS {
        for (kind, data) in inputs(len as usize) {
            let case = |name, packed: &[u8]| Case {
                name,
                kind,
                len,
                packed: packed.len(),
            };
            let mut out = Vec::with_capacity(data.len() + data.len() / 8 + 1024);
            for (name, level) in [
                ("encode, level 0", Level::NONE),
                ("encode, level 1", Level::FASTEST),
                ("encode, level 6", Level::DEFAULT),
                ("encode, level 9", Level::BEST),
            ] {
                case(name, &gzip::compress(&data, level)).run(|| {
                    out.clear();
                    let mut encoder = Deflater::new(level);
                    encoder.write(black_box(&data), &mut out);
                    encoder.finish(&mut out);
                    black_box(&out);
                })?;
            }
            let framed = gzip::compress(&data, Level::DEFAULT);
            let raw = &framed[10..framed.len() - 8];
            let mut inflater = Inflater::new();
            case("Inflater", &framed).run(|| {
                out.clear();
                inflater.reset();
                let progress = inflater.feed_to_vec(black_box(raw), &mut out);
                assert!(progress.is_ok_and(|progress| progress.status == Status::StreamEnd));
            })?;
            let mut decoder = GzipDecoder::new();
            case("GzipDecoder", &framed).run(|| {
                out.clear();
                assert!(decoder.feed_to_vec(black_box(&framed), &mut out).is_ok());
            })?;
            case("gzip::decompress", &framed).run(|| {
                assert!(black_box(gzip::decompress(black_box(&framed))).is_ok());
            })?;
            assert_eq!(out, data);
        }
    }
    let data = [7; 258];
    for len in [7, 15, 30, 258] {
        let other = data[..len as usize].to_vec();
        let case = Case {
            name: "common_prefix_len",
            kind: "equal",
            len,
            packed: 0,
        };
        case.run(|| {
            black_box(common_prefix_len(black_box(&data), black_box(&other)));
        })?;
    }
    Ok(())
}
