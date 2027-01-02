// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Measure writing, reading and reading in pieces.

#![forbid(unsafe_code)]

use std::hint::black_box;
use std::io::{self, Write as _};
use std::time::Instant;

use thin_rust_base64::{
    Base64Decoder, Whitespace, decode_to_slice, decode_url_to_slice, encode_to_slice,
    encode_url_to_slice, encoded_len,
};

fn elapsed(calls: u32, work: &mut impl FnMut()) -> f64 {
    let start = Instant::now();
    for _ in 0..calls {
        work();
    }
    start.elapsed().as_secs_f64() * 1e9
}

fn measure(
    out: &mut impl io::Write,
    operation: &str,
    len: usize,
    mut work: impl FnMut(),
) -> io::Result<()> {
    let mut calls = 1;
    while elapsed(calls, &mut work) < 2e6 {
        calls *= 2;
    }
    let mut times = [0.0; 11];
    for time in &mut times {
        *time = elapsed(calls, &mut work) / f64::from(calls);
    }
    times.sort_by(f64::total_cmp);
    writeln!(
        out,
        "{operation} {len} {calls} {:.2} {:.2} {:.2}",
        times[5], times[0], times[10]
    )
}

#[expect(
    clippy::disallowed_methods,
    reason = "the table is this benchmark's result on standard output"
)]
fn main() -> io::Result<()> {
    let mut out = io::stdout().lock();
    writeln!(out, "operation bytes calls median_ns min_ns max_ns")?;
    for len in [3, 32, 256, 4096, 65536] {
        let bytes: Vec<u8> = (0..=u8::MAX).cycle().take(len).collect();
        let Some(size) = encoded_len(len) else {
            unreachable!("a small input has a length")
        };
        let mut text = vec![0; size];
        let mut back = vec![0; len];
        assert_eq!(encode_to_slice(&bytes, &mut text), Ok(size));
        assert_eq!(
            decode_to_slice(&text, Whitespace::Refuse, &mut back),
            Ok(len)
        );
        assert_eq!(back, bytes);
        let mut written = text.clone();
        measure(&mut out, "encode", len, || {
            assert!(black_box(encode_to_slice(black_box(&bytes), &mut written)).is_ok());
        })?;
        measure(&mut out, "decode", len, || {
            let read = decode_to_slice(black_box(&text), Whitespace::Refuse, &mut back);
            assert!(black_box(read).is_ok());
        })?;
        let mut url = vec![0; size];
        let Ok(url_len) = encode_url_to_slice(&bytes, &mut url) else {
            unreachable!("the padded size holds the unpadded text")
        };
        url.truncate(url_len);
        assert_eq!(decode_url_to_slice(&url, &mut back), Ok(len));
        assert_eq!(back, bytes);
        let mut written_url = url.clone();
        measure(&mut out, "encode-url", len, || {
            let wrote = encode_url_to_slice(black_box(&bytes), &mut written_url);
            assert!(black_box(wrote).is_ok());
        })?;
        measure(&mut out, "decode-url", len, || {
            let read = decode_url_to_slice(black_box(&url), &mut back);
            assert!(black_box(read).is_ok());
        })?;
        measure(&mut out, "pieces-of-4096", len, || {
            let mut reader = Base64Decoder::new(Whitespace::Skip);
            let mut at = 0;
            for piece in black_box(&text).chunks(4096) {
                let Ok(read) = reader.feed(piece, &mut back[at..]) else {
                    unreachable!("the text is valid")
                };
                at += read;
            }
            assert!(black_box(reader.finish()).is_ok());
        })?;
    }
    Ok(())
}
