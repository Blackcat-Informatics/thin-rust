// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! What holds for the DEFLATE, zlib and gzip readers on any bytes. The fuzz target
//! and the corpus test both call it.

use thin_rust_deflate::{
    Error, ErrorKind, GzipDecoder, Inflater, Level, Status, gzip, inflate, zlib,
};

const LIMIT: u64 = 1 << 18;

type Decoded = Result<Vec<u8>, Error>;

/// Decodes a raw stream from chunks of `width` bytes into pieces of `room` bytes.
fn inflate_chunks(data: &[u8], width: usize, room: usize) -> Decoded {
    let mut inflater = Inflater::new();
    inflater.set_limit(LIMIT);
    let (mut out, mut piece) = (Vec::new(), vec![0; room]);
    let mut taken = 0;
    for mut chunk in data.chunks(width) {
        loop {
            let progress = inflater.feed(chunk, &mut piece)?;
            out.extend_from_slice(&piece[..progress.written]);
            chunk = &chunk[progress.consumed..];
            taken += progress.consumed;
            match progress.status {
                Status::NeedsInput => break,
                Status::OutputFull => {}
                Status::StreamEnd => {
                    let end = taken - inflater.trailing_bytes().len();
                    if end == data.len() {
                        return Ok(out);
                    }
                    // The reader of a whole stream refuses the bytes that follow it.
                    assert_eq!(inflate::decompress_with_limit(&data[..end], LIMIT), Ok(out));
                    let refusal = inflate::decompress_with_limit(data, LIMIT);
                    assert_eq!(
                        refusal.as_ref().map_err(Error::kind),
                        Err(ErrorKind::TrailingData)
                    );
                    return refusal;
                }
            }
        }
    }
    // The input ends inside the stream, which the whole reader refuses as truncated.
    let refusal = inflate::decompress_with_limit(data, LIMIT);
    assert_eq!(
        refusal.as_ref().err().map(Error::kind),
        Some(ErrorKind::Truncated)
    );
    refusal
}

fn gunzip_chunks(data: &[u8], width: usize, room: usize) -> Decoded {
    let mut decoder = GzipDecoder::new();
    decoder.set_limit(LIMIT);
    let (mut out, mut piece) = (Vec::new(), vec![0; room]);
    for mut chunk in data.chunks(width) {
        loop {
            let progress = decoder.feed(chunk, &mut piece)?;
            out.extend_from_slice(&piece[..progress.written]);
            chunk = &chunk[progress.consumed..];
            if progress.status == Status::NeedsInput {
                break;
            }
        }
    }
    decoder.finish()?;
    Ok(out)
}

/// A decode gives the same bytes or the same refusal when it is repeated. Raw DEFLATE
/// and gzip do so for every division of their input and output. A decode stays within
/// its limit, a lower limit refuses it, and a refused zlib stream leaves the output of
/// the caller as it was. What is compressed is given back.
///
/// # Panics
///
/// Panics when one of these does not hold.
pub fn check(data: &[u8]) {
    type Whole = fn(&[u8], u64) -> Decoded;
    let readers: [Whole; 3] = [
        inflate::decompress_with_limit,
        zlib::decompress_with_limit,
        gzip::decompress_with_limit,
    ];
    for read in readers {
        let first = read(data, LIMIT);
        assert_eq!(read(data, LIMIT), first);
        if let Ok(bytes) = &first {
            let len = bytes.len() as u64;
            assert!(len <= LIMIT);
            assert_eq!(read(data, len), first);
            if len > 0 {
                let refusal = read(data, len - 1).map_err(|error| error.kind());
                assert_eq!(refusal, Err(ErrorKind::LimitExceeded { limit: len - 1 }));
            }
        }
    }
    let mut out = vec![0xaa];
    if zlib::ZlibDecoder::default()
        .decompress_into(data, &mut out, LIMIT)
        .is_err()
    {
        assert_eq!(out, [0xaa], "a refusal restores the output");
    }
    for (width, room) in [(1, 1), (3, 64), (64, 7), (data.len().max(1), 4096)] {
        assert_eq!(
            inflate_chunks(data, width, room),
            inflate::decompress_with_limit(data, LIMIT),
            "DEFLATE in chunks of {width} to {room}"
        );
        assert_eq!(
            gunzip_chunks(data, width, room),
            gzip::decompress_with_limit(data, LIMIT),
            "gzip in chunks of {width} to {room}"
        );
    }
    let level = Level::new(data.len().to_le_bytes()[0] % 10).unwrap_or_default();
    assert_eq!(
        gzip::decompress_with_limit(&gzip::compress(data, level), data.len() as u64).as_deref(),
        Ok(data)
    );
}
