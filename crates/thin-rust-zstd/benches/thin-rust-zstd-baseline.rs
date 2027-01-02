// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Reuse an encoder and decoder across independent records, with and without vector dispatch.
#![forbid(unsafe_code)]
use std::io::Write as _;
use std::{hint::black_box, time::Instant};
use thin_rust_zstd::{
    Backend, DecodeLimits, Decoder, Encoder, EncoderOptions, SinkError, compress_bound,
};

fn batches(
    mut work: impl FnMut() -> Result<(), thin_rust_zstd::Error>,
    n: usize,
) -> Result<(u128, u128, u128), thin_rust_zstd::Error> {
    work()?;
    let mut samples = [0; 15];
    for sample in &mut samples {
        let start = Instant::now();
        for _ in 0..n {
            work()?;
        }
        *sample = start.elapsed().as_nanos() / n as u128;
    }
    samples.sort_unstable();
    Ok((samples[7], samples[0], samples[14]))
}
/// Send 8 MiB of log records or pseudo-random bytes to a host that copies each
/// piece, from a vector reserved for the whole stream or through a sink.
#[expect(
    clippy::disallowed_methods,
    reason = "the table is this benchmark's result on standard output"
)]
fn delivery() -> Result<(), Box<dyn std::error::Error>> {
    const LEN: usize = 8 << 20;
    let opts = EncoderOptions::default();
    let mut enc = Encoder::new(opts)?;
    enc.prepare()?;
    let mut whole = Vec::with_capacity(compress_bound(LEN, opts).ok_or("bound")?);
    let mut staging = Vec::with_capacity(compress_bound(128 * 1024, opts).ok_or("bound")?);
    let mut host = vec![0; 1 << 16];
    for name in ["logs", "random"] {
        let mut input = Vec::with_capacity(LEN + 200);
        let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
        for i in 0u32.. {
            if input.len() >= LEN {
                break;
            }
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            if name == "logs" {
                writeln!(
                    input,
                    "row {i} records from <https://example.org/namespace/{}> value \"{}\"",
                    i % 31,
                    seed >> 44
                )?;
            } else {
                input.extend_from_slice(&seed.to_le_bytes());
            }
        }
        input.truncate(LEN);
        let mut take = |bytes: &[u8]| {
            for part in bytes.chunks(host.len()) {
                host[..part.len()].copy_from_slice(part);
                black_box(&host);
            }
            Ok::<(), thin_rust_zstd::Error>(())
        };
        let vector = batches(
            || {
                enc.reset();
                whole.clear();
                enc.write(black_box(&input), &mut whole)?;
                enc.finish(&mut whole)?;
                take(&whole)
            },
            1,
        )?;
        let mut sent = 0;
        let mut sink = |bytes: &[u8]| {
            sent += bytes.len();
            take(bytes)
        };
        let flat = |error| match error {
            SinkError::Codec(error) | SinkError::Sink(error) => error,
        };
        let streamed = batches(
            || {
                enc.reset();
                enc.write_to(black_box(&input), &mut staging, &mut sink)
                    .map_err(flat)?;
                enc.finish_to(&mut staging, &mut sink).map_err(flat)
            },
            1,
        )?;
        // One warm-up and 15 batches.
        assert_eq!(sent, 16 * whole.len());
        writeln!(
            std::io::stdout().lock(),
            "deliver {name} {LEN} to {} bytes, vector of {} bytes {vector:?} ns, sink staging {} bytes {streamed:?} ns",
            whole.len(),
            whole.capacity(),
            staging.capacity()
        )?;
    }
    Ok(())
}
#[expect(
    clippy::disallowed_methods,
    reason = "the table is this benchmark's result on standard output"
)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    delivery()?;
    let row = b"host,measurement,sequence,temperature,source,unit\n";
    let mut mixed = Vec::new();
    for i in 0..1600 {
        mixed.extend_from_slice(row);
        mixed.extend_from_slice(i.to_string().as_bytes());
    }
    let repeated = row.repeat(2500);
    let mut logs = Vec::new();
    let mut value = 5u32;
    for i in 0..6000 {
        value = value.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        writeln!(
            logs,
            "row {i} records from <https://example.org/namespace/{}> value \"{}\"",
            i % 31,
            value >> 12
        )?;
    }
    for (name, input, count, level) in [
        ("short", row.as_slice(), 300, 3),
        ("repeated", &repeated, 24, 3),
        ("mixed", &mixed, 10, 3),
        ("logs", &logs, 4, 3),
        ("logs", &logs, 4, 4),
        ("logs", &logs, 4, 7),
        ("logs", &logs, 4, 13),
        ("logs", &logs, 4, 19),
    ] {
        for backend in Backend::available() {
            // Isolate search effort on one backend after comparing match kernels.
            if level > 3 && backend != Backend::selected() {
                continue;
            }
            let opts = EncoderOptions {
                level,
                backend: Some(backend),
                ..EncoderOptions::default()
            };
            let mut enc = Encoder::new(opts)?;
            let mut dec = Decoder::new(DecodeLimits::http(input.len() as u64));
            let mut packed = Vec::with_capacity(compress_bound(input.len(), opts).ok_or("bound")?);
            let mut bytes = Vec::with_capacity(input.len());
            let mut step = || {
                packed.clear();
                enc.compress_into(black_box(input), &mut packed)?;
                black_box(&packed);
                Ok(())
            };
            let pack = batches(&mut step, count)?;
            let unpack = batches(
                || {
                    bytes.clear();
                    dec.decompress_into(black_box(&packed), &mut bytes)?;
                    black_box(&bytes);
                    Ok(())
                },
                count,
            )?;
            assert_eq!(bytes, input);
            writeln!(
                std::io::stdout().lock(),
                "{name} level {level} {backend:?} {} to {} bytes, encode {pack:?} ns, decode {unpack:?} ns, workspaces {} and {}",
                input.len(),
                packed.len(),
                enc.workspace_bytes(),
                dec.workspace_bytes()
            )?;
        }
    }
    Ok(())
}
