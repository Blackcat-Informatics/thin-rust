// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Read a document in both modes and rewrite it. The document is a generated
//! array of records, or the deterministic CBOR file that an argument names.
//! The rewritten bytes must equal the input.
#![forbid(unsafe_code)]

use std::{
    hint::black_box,
    io::{self, Write as _},
    time::Instant,
};
use thin_rust_cbor::{Error, Event, Limits, Mode, Policy, Reader, Writer};

const LIMITS: Limits = Limits {
    input: 1 << 26,
    output: 1 << 26,
    depth: 64,
    string: 1 << 20,
    events: 1 << 26,
};

fn records() -> Result<Vec<u8>, Error> {
    let mut out = Vec::new();
    let mut writer = Writer::new(&mut out, LIMITS);
    writer.event(Event::BeginArray(Some(512)))?;
    for id in 0..512_u16 {
        writer.event(Event::BeginMap(Some(3)))?;
        writer.event(Event::Text("id"))?;
        writer.event(Event::Unsigned(u64::from(id) * 97))?;
        writer.event(Event::Text("name"))?;
        writer.event(Event::Text("a record of moderate length"))?;
        writer.event(Event::Text("ratio"))?;
        writer.event(Event::Float((f64::from(id) / 3.0).into()))?;
    }
    writer.finish()?;
    Ok(out)
}

fn read(input: &[u8], mode: Mode, out: &mut Vec<u8>) -> Result<(), Error> {
    out.clear();
    Reader::new(input, Policy { mode, tags: &[] }, LIMITS)?.finish()
}

fn rewrite(input: &[u8], mode: Mode, out: &mut Vec<u8>) -> Result<(), Error> {
    out.clear();
    let mut reader = Reader::new(input, Policy { mode, tags: &[] }, LIMITS)?;
    let mut writer = Writer::new(out, LIMITS);
    while let Some(token) = reader.next_event()? {
        writer.event(token.event)?;
    }
    writer.finish()
}

type Operation = fn(&[u8], Mode, &mut Vec<u8>) -> Result<(), Error>;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args().skip(1).find(|arg| !arg.starts_with("--"));
    let input = match &path {
        Some(path) => std::fs::read(path)?,
        None => records()?,
    };
    let mut out = Vec::new();
    rewrite(&input, Mode::Deterministic, &mut out)?;
    assert_eq!(out, input, "the rewritten bytes differ from the input");
    let mut stdout = io::stdout().lock();
    writeln!(
        stdout,
        "{} bytes, rewritten without a difference",
        input.len()
    )?;
    let operations: [(&str, Operation, Mode); 3] = [
        ("read lax", read, Mode::Lax),
        ("read deterministic", read, Mode::Deterministic),
        ("read deterministic and write", rewrite, Mode::Deterministic),
    ];
    for (name, operation, mode) in operations {
        let mut batch = |calls: u32| -> Result<f64, Error> {
            let start = Instant::now();
            for _ in 0..calls {
                operation(black_box(&input), mode, &mut out)?;
                black_box(&out);
            }
            Ok(start.elapsed().as_secs_f64() * 1e6 / f64::from(calls))
        };
        let mut calls = 1;
        while batch(calls)? * f64::from(calls) < 4e3 {
            calls *= 2;
        }
        let mut samples = [0.0; 25];
        for sample in &mut samples {
            *sample = batch(calls)?;
        }
        samples.sort_by(f64::total_cmp);
        writeln!(
            stdout,
            "{name}: {calls} calls per batch, us per call median {:.2} range {:.2} to {:.2}",
            samples[12], samples[0], samples[24]
        )?;
    }
    Ok(())
}
