// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The gzip forms over `std::io`: progress, faults of the inner stream and the
//! errors they pass on.

use std::io::{self, ErrorKind as IoKind, Read, Write};

use crate::support::{lines, text};
use thin_rust_deflate::{Error, ErrorKind, GzipReader, GzipWriter, Inflater, Level, gzip};

/// Gives one byte for each read.
struct Trickle<'a>(&'a [u8]);

impl Read for Trickle<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let len = buf.len().min(1);
        self.0.read(&mut buf[..len])
    }
}

/// Takes seven bytes for each write, and refuses the calls that `refuse` names.
#[derive(Default)]
struct Narrow {
    bytes: Vec<u8>,
    calls: usize,
    refuse: Vec<usize>,
}

impl Write for Narrow {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.calls += 1;
        if self.refuse.contains(&self.calls) {
            return Err(IoKind::WouldBlock.into());
        }
        let taken = bytes.len().min(7);
        self.bytes.extend_from_slice(&bytes[..taken]);
        Ok(taken)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// The error of the crate inside an I/O error.
fn cause(error: &io::Error) -> Option<Error> {
    error.get_ref()?.source()?.downcast_ref().copied()
}

#[test]
fn a_reader_decodes_every_member_and_reports_the_end_once() {
    let data = text(70_000, 11);
    let framed = [
        gzip::compress(&data, Level::DEFAULT),
        gzip::compress(b"second", Level::NONE),
    ]
    .concat();
    let expected = [data.as_slice(), b"second"].concat();
    let mut out = Vec::new();
    assert!(
        GzipReader::new(Trickle(&framed))
            .read_to_end(&mut out)
            .is_ok()
    );
    assert_eq!(out, expected);

    let mut reader = GzipReader::new(framed.as_slice());
    assert!(matches!(reader.read(&mut []), Ok(0)));
    out.clear();
    assert!(reader.read_to_end(&mut out).is_ok());
    assert_eq!(out, expected);
    assert!(matches!(reader.read(&mut [0; 9]), Ok(0)));
    assert_eq!(reader.get_ref(), &[]);
    assert_eq!(reader.into_inner(), []);
}

#[test]
fn a_reader_passes_the_refusal_on_with_its_offset() {
    let framed = gzip::compress(b"first member", Level::DEFAULT);
    let trailer = framed.len() as u64 - 8;
    let read = |input: &[u8]| GzipReader::new(input).read_to_end(&mut Vec::new());

    let mut bad = framed.clone();
    bad[framed.len() - 8] ^= 1;
    let Err(error) = read(&bad) else {
        unreachable!("the checksum is wrong")
    };
    assert_eq!(error.kind(), IoKind::InvalidData);
    let found = cause(&error).map(|error| (error.kind(), error.offset()));
    assert!(matches!(found, Some((ErrorKind::CrcMismatch { member: 0, .. }, at)) if at == trailer));

    let Err(error) = read(&framed[..framed.len() - 1]) else {
        unreachable!("the trailer is cut")
    };
    assert_eq!(error.kind(), IoKind::UnexpectedEof);
    assert_eq!(
        cause(&error).map(|error| error.kind()),
        Some(ErrorKind::Truncated)
    );

    let Err(error) = GzipReader::with_limit(framed.as_slice(), 11).read_to_end(&mut Vec::new())
    else {
        unreachable!("the output has twelve bytes")
    };
    let limit = ErrorKind::LimitExceeded { limit: 11 };
    assert_eq!(cause(&error).map(|error| error.kind()), Some(limit));
}

#[test]
fn a_writer_gives_the_bytes_of_the_slice_form() {
    let data = lines(150_000, 7);
    for level in [Level::NONE, Level::FASTEST, Level::DEFAULT] {
        let mut writer = GzipWriter::new(Vec::new(), level);
        assert!(data.chunks(4999).all(|part| writer.write_all(part).is_ok()));
        let Ok(framed) = writer.finish() else {
            unreachable!("a vector takes every byte")
        };
        assert_eq!(framed, gzip::compress(&data, level));
    }
}

#[test]
fn a_writer_loses_nothing_when_its_sink_refuses() {
    let data = vec![0xa5; 100_000];
    // The first refusal interrupts a flush and the second one a write.
    let sink = Narrow {
        refuse: vec![3, 4],
        ..Narrow::default()
    };
    let mut writer = GzipWriter::new(sink, Level::NONE);
    let Ok(first) = writer.write(&data) else {
        unreachable!("the sink takes the header")
    };
    assert!(first > 0 && first < data.len());
    assert!(
        writer
            .flush()
            .is_err_and(|error| error.kind() == IoKind::WouldBlock)
    );
    let refused = writer.write(&data[first..]);
    assert!(refused.is_err_and(|error| error.kind() == IoKind::WouldBlock));
    assert!(writer.write_all(&data[first..]).is_ok());
    let Ok(sink) = writer.finish() else {
        unreachable!("the sink takes the rest")
    };
    assert_eq!(gzip::decompress(&sink.bytes), Ok(data));
}

#[test]
fn a_flush_makes_what_was_written_readable() {
    let mut framed = Vec::new();
    let mut writer = GzipWriter::new(&mut framed, Level::DEFAULT);
    assert!(writer.write_all(b"first segment").is_ok());
    assert!(writer.flush().is_ok());
    drop(writer);
    // The member has no trailer, and its body holds every byte.
    let mut out = Vec::new();
    let progress = Inflater::new().feed_to_vec(&framed[10..], &mut out);
    assert!(progress.is_ok());
    assert_eq!(out, b"first segment");
    let refused = gzip::decompress(&framed).map_err(|error| error.kind());
    assert_eq!(refused, Err(ErrorKind::Truncated));
}
