// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Measure validation and writing of records, of one large map in three key
//! orders and of a list of integers.

#![forbid(unsafe_code)]

use std::hint::black_box;
use std::io::{self, Write as _};
use std::time::Instant;

use thin_rust_alloc_probe::{CountingAllocator, CurrentThreadWindow};
#[global_allocator]
static COUNT: CountingAllocator = CountingAllocator;

use thin_rust_cbor::{
    Decoder, Encoder, Event, Options, Profile, Reader, Sequence, Writer, encode_into,
    transcode_into, validate,
};
use thin_rust_testkit::rng::SplitMix64;

/// Bytes of one item from its events.
fn item(events: &[Event<'_>]) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    encode_into(events, Options::default(), &mut out).map_err(io::Error::other)?;
    Ok(out)
}

fn map(keys: &[String]) -> io::Result<Vec<u8>> {
    let mut events = vec![Event::BeginMap(Some(keys.len() as u64))];
    for key in keys {
        events.extend([Event::Text(key), Event::Unsigned(1)]);
    }
    events.push(Event::End);
    item(&events)
}

fn records() -> io::Result<Vec<u8>> {
    let mut events = vec![Event::BeginArray(Some(1000))];
    for at in 0..1000 {
        events.extend([
            Event::BeginMap(Some(4)),
            Event::Text("id"),
            Event::Unsigned(at),
            Event::Text("name"),
            Event::Text("a short name"),
            Event::Text("tags"),
            Event::BeginArray(Some(2)),
            Event::Text("one"),
            Event::Text("two"),
            Event::End,
            Event::Text("digest"),
            Event::Bytes(&[7; 32]),
            Event::End,
        ]);
    }
    events.push(Event::End);
    item(&events)
}

fn fixtures() -> io::Result<Vec<(&'static str, Vec<u8>)>> {
    let ascending: Vec<String> = (0..10_000).map(|at| format!("key-{at:08}")).collect();
    let descending: Vec<String> = ascending.iter().rev().cloned().collect();
    let mut shuffled = ascending.clone();
    let mut random = SplitMix64::new(1);
    for at in (1..shuffled.len()).rev() {
        shuffled.swap(at, random.below_usize(at + 1));
    }
    let mut integers = vec![Event::BeginArray(None)];
    integers.extend((0..10_000).map(|at| Event::Unsigned(at * 7)));
    integers.push(Event::End);
    Ok(vec![
        ("records", records()?),
        ("ascending-keys", map(&ascending)?),
        ("descending-keys", map(&descending)?),
        ("shuffled-keys", map(&shuffled)?),
        ("integers", item(&integers)?),
    ])
}

#[expect(
    clippy::disallowed_methods,
    reason = "the table is this benchmark's result on standard output"
)]
fn main() -> io::Result<()> {
    let inputs = fixtures()?;
    let mut out = io::stdout().lock();
    writeln!(
        out,
        "reader_bytes {} writer_bytes {} event_bytes {}",
        size_of::<Reader<'_>>(),
        size_of::<Writer<'_>>(),
        size_of::<Event<'_>>()
    )?;
    writeln!(out, "input bytes operation median_mb_s min_mb_s max_mb_s")?;
    for (name, input) in &inputs {
        let mut reader = Reader::new(input, Options::default()).map_err(io::Error::other)?;
        let mut events = Vec::new();
        while let Some(event) = reader.next_event().map_err(io::Error::other)? {
            events.push(event);
        }
        let mut bytes = Vec::with_capacity(input.len() + 16);
        memory(name, input, &events, &mut bytes, &mut out)?;
        for operation in [
            "validate",
            "write",
            "write-deterministic",
            "transcode",
            "normalize",
        ] {
            let mut rates = [0.0; 11];
            for rate in &mut rates {
                let start = Instant::now();
                let mut calls = 0_u32;
                while start.elapsed().as_millis() < 20 {
                    let mut options = Options::default();
                    let result = if operation == "validate" {
                        validate(black_box(input), options)
                    } else {
                        if matches!(operation, "write-deterministic" | "normalize") {
                            options.profile = Profile::Deterministic;
                        }
                        bytes.clear();
                        if matches!(operation, "transcode" | "normalize") {
                            transcode_into(
                                black_box(input),
                                Options::default(),
                                options,
                                &mut bytes,
                            )
                        } else {
                            encode_into(black_box(&events), options, &mut bytes)
                        }
                    };
                    result.map_err(io::Error::other)?;
                    calls += 1;
                }
                let length = u32::try_from(input.len()).map_err(io::Error::other)?;
                let megabytes = f64::from(length) * f64::from(calls) / 1e6;
                *rate = megabytes / start.elapsed().as_secs_f64();
            }
            rates.sort_by(f64::total_cmp);
            writeln!(
                out,
                "{name} {} {operation} {:.0} {:.0} {:.0}",
                input.len(),
                rates[5],
                rates[0],
                rates[10]
            )?;
        }
    }
    Ok(())
}

fn memory(
    name: &str,
    input: &[u8],
    events: &[Event<'_>],
    out: &mut Vec<u8>,
    report: &mut impl io::Write,
) -> io::Result<()> {
    let mut decoder = Decoder::default();
    let mut encoder = Encoder::default();
    let strict = Options {
        profile: Profile::Deterministic,
        ..Options::default()
    };
    for operation in ["validate", "write", "transcode", "normalize", "sequence"] {
        decoder.release();
        encoder.release();
        let mut seq = Sequence::new(Options::default());
        for mode in ["cold", "warm"] {
            out.clear();
            let window = CurrentThreadWindow::open();
            match operation {
                "validate" => {
                    black_box(
                        decoder
                            .validate(input, Options::default())
                            .map_err(io::Error::other)?,
                    );
                }
                "write" => {
                    encoder
                        .encode_into(events, strict, out)
                        .map_err(io::Error::other)?;
                }
                "sequence" => {
                    seq.reset();
                    for part in input.chunks(4096) {
                        seq.feed(part, |_, item| {
                            black_box(item);
                        })
                        .map_err(|e| io::Error::other(format!("{e:?}")))?;
                    }
                    seq.finish()
                        .map_err(|e| io::Error::other(format!("{e:?}")))?;
                }
                _ => decoder
                    .transcode(
                        input,
                        Options::default(),
                        &mut encoder,
                        if operation == "normalize" {
                            strict
                        } else {
                            Options::default()
                        },
                        out,
                    )
                    .map(|_| ())
                    .map_err(io::Error::other)?,
            }
            let sample = window.close_detailed();
            match operation {
                "write" | "normalize" => validate(out, strict).map_err(io::Error::other)?,
                "transcode" => assert_eq!(out, input),
                _ => {}
            }
            let m = sample.measurement;
            writeln!(
                report,
                "{name} {mode} {operation} fresh={} resize={} requested={} peak={} retained={} scratch={}",
                sample.fresh_allocations,
                sample.reallocations,
                m.requested_bytes,
                m.peak_working_bytes,
                m.retained_bytes,
                decoder.workspace_bytes() + encoder.workspace_bytes() + seq.workspace_bytes()
            )?;
        }
    }
    Ok(())
}
