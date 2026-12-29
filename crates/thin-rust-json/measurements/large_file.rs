// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Check a large JSON file with bounded streaming input and output.
#![forbid(unsafe_code)]

use std::{
    env,
    fs::File,
    io::{Read as _, Write as _},
};
use std::{hint::black_box, time::Instant};
use thin_rust_json::{Error, Event, JsonLines, Limits, Options, Reader, StreamReader, Writer};

// Exercise both raw UTF-8 and surrogate escapes, a repeated name,
// heterogeneous arrays, punctuation inside strings and a large exponent.
const RECORD: &str = r#"{"version":"2.1.0-rc.3+build.7","data":[{"k":1,"\u006b":-0.0100E+3000,"🐈":"\ud83d\udc08\n\"\\"},[{},[],true,false,null]],"note":",:]{"}"#;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args_os().skip(1);
    let path = args.next().ok_or("supply a scratch file path")?;
    if path == "--throughput" {
        return throughput().map_err(Into::into);
    }
    let min_bytes = args
        .next()
        .ok_or("supply a byte count")?
        .into_string()
        .map_err(|_| "invalid byte count")?
        .parse::<usize>()?;
    let mut file = File::create_new(&path)?;
    let padding = "a".repeat(16_381);
    let row = format!(r#",[{RECORD},"{padding}"]"#);
    let rows = min_bytes.div_ceil(row.len());
    file.write_all(b"[null")?;
    for _ in 0..rows {
        file.write_all(row.as_bytes())?;
    }
    file.write_all(b"]")?;
    file.flush()?;
    let total = rows * row.len() + 6;
    drop(file);
    let mut input = File::open(path)?;
    assert_eq!(input.metadata()?.len(), total as u64);
    let limits = Limits {
        input: total,
        depth: 6,
        output: total,
        work: 32,
    };
    let mut reader = StreamReader::new(limits, padding.len() + 2);
    let mut storage = String::new();
    let mut writer = Writer::compact(
        &mut storage,
        Options {
            limits,
            ..Options::default()
        },
    );
    let mut drained = 0usize;
    let mut buf = vec![0; 65_521];
    let (mut versions, mut cats, mut numbers, mut payloads) = (0, 0, 0, 0);
    loop {
        let n = input.read(&mut buf)?;
        if n == 0 {
            break;
        }
        let mut chunk = &buf[..n];
        while let Some(event) = reader.next_event(&mut chunk)? {
            writer.event(&event)?;
            match event {
                Event::String(s) if s == "2.1.0-rc.3+build.7" => versions += 1,
                Event::String(s) if s == "🐈\n\"\\" => cats += 1,
                Event::String(s) if s == padding => payloads += 1,
                Event::Number("-0.0100E+3000") => numbers += 1,
                _ => (),
            }
        }
        writer.drain(|text| {
            drained += text.len();
            Ok::<_, std::io::Error>(())
        })?;
    }
    assert_eq!(
        (versions, cats, numbers, payloads),
        (rows, rows, rows, rows)
    );
    assert_eq!(reader.position(), total);
    assert!(reader.retained_bytes() < buf.len());
    assert_eq!(reader.finish()?, None);
    // The escaped repeated key shrinks by five bytes and the surrogate pair by eight.
    assert_eq!(drained, total - rows * 13);
    assert_eq!(writer.written(), drained);
    writer.finish()?;
    assert!(storage.capacity() < 4 * buf.len());
    println!(
        "{rows} records, {total} input bytes, {drained} output bytes, {} bytes of reader capacity, {} bytes of output capacity",
        reader.retained_bytes(),
        storage.capacity()
    );
    Ok(())
}

fn count(mut reader: Reader<'_>, scratch: &mut String) -> Result<usize, Error> {
    let mut events = 0;
    while let Some(event) = reader.next_event_into(scratch)? {
        black_box(event);
        events += 1;
    }
    Ok(events)
}

fn throughput() -> Result<(), Error> {
    let limits = Limits::default();
    for (name, row) in [
        ("nested", RECORD.to_owned()),
        ("numbers", "[12,0.123,-1e-2,12]".to_owned()),
        ("long", format!(r#""{}""#, "a".repeat(16_381))),
    ] {
        let rows = (2 << 20) / row.len();
        let array = format!("[{}]", vec![row.as_str(); rows].join(","));
        let lines = format!("{row}\n").repeat(rows);
        let mut scratch = String::new();
        let expected = count(Reader::text(&row, limits)?, &mut scratch)? * rows + 2;
        let mut rates = [[0.0_f64; 25]; 3];
        for batch in 0..=25 {
            for index in 0..3 {
                let mode = (index + batch) % 3;
                let input = if mode == 2 {
                    lines.as_bytes()
                } else {
                    array.as_bytes()
                };
                let start = Instant::now();
                let input = black_box(input);
                let events = match mode {
                    0 => count(Reader::new(input, limits)?, &mut scratch)?,
                    1 => {
                        let mut stream = StreamReader::new(limits, 20 << 10);
                        let mut n = 0;
                        for mut chunk in input.chunks(65_521) {
                            while let Some(event) = stream.next_event(&mut chunk)? {
                                black_box(event);
                                n += 1;
                            }
                        }
                        n + usize::from(stream.finish()?.is_some())
                    }
                    _ => {
                        let mut stream = JsonLines::new(limits);
                        // Account for the outer array's opening and closing events.
                        let mut n = 2;
                        for mut chunk in input.chunks(65_521) {
                            while let Some(record) = stream.next_record(&mut chunk)? {
                                n += count(record, &mut scratch)?;
                            }
                        }
                        if let Some(record) = stream.finish()? {
                            n += count(record, &mut scratch)?;
                        }
                        n
                    }
                };
                let elapsed = start.elapsed();
                assert_eq!(events, expected);
                if batch != 0 {
                    rates[mode][batch - 1] = input.len() as f64 / elapsed.as_secs_f64() / 1e6;
                    println!(
                        "{name} {mode} {} bytes {events} events {} ns",
                        input.len(),
                        elapsed.as_nanos()
                    );
                }
            }
        }
        for (label, mut samples) in ["Reader", "StreamReader", "JsonLines"]
            .into_iter()
            .zip(rates)
        {
            samples.sort_by(f64::total_cmp);
            println!(
                "{name} {label} MB/s median {:.1} quartiles {:.1} to {:.1}",
                samples[12], samples[6], samples[18]
            );
        }
    }
    Ok(())
}
