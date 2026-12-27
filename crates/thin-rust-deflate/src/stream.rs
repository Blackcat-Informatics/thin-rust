// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The gzip forms over [`std::io`].

use core::fmt;
use std::io::{self, Read, Write};

use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;

use thin_rust_crc32::Crc32;

use crate::deflate::{Deflater, Level};
use crate::gzip::{GzipDecoder, HEADER};

/// A reader that decodes the gzip file it reads from `R`.
///
/// A read returns `Ok(0)` at the end only once every member has passed its
/// checks. A refusal is an [`io::Error`] at the read that reaches it. Its kind
/// is `UnexpectedEof` for a truncated file and `InvalidData` for any other
/// fault, and its cause is the [`Error`](crate::Error). An error of `R` passes
/// through unchanged, and a later read goes on from there.
///
/// A reader holds a [`GzipDecoder`] and an input buffer of 32 KiB.
///
/// ```
/// use std::io::{self, Read as _};
/// use thin_rust_deflate::{GzipReader, Level, gzip};
///
/// let file = gzip::compress(b"over any reader", Level::DEFAULT);
/// let mut out = String::new();
/// GzipReader::with_limit(file.as_slice(), 1000).read_to_string(&mut out)?;
/// assert_eq!(out, "over any reader");
/// # Ok::<(), io::Error>(())
/// ```
pub struct GzipReader<R> {
    inner: R,
    decoder: GzipDecoder,
    buf: Box<[u8]>,
    start: usize,
    end: usize,
    eof: bool,
}

/// Shows the decoder and leaves the inner reader out.
impl<R> fmt::Debug for GzipReader<R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GzipReader")
            .field("decoder", &self.decoder)
            .finish_non_exhaustive()
    }
}

impl<R: Read> GzipReader<R> {
    /// A reader over `inner`, without a limit.
    pub fn new(inner: R) -> Self {
        Self::with_decoder(inner, GzipDecoder::new())
    }

    /// A reader over `inner` that refuses more than `limit` decoded bytes, as
    /// [`GzipDecoder::set_limit`] does.
    pub fn with_limit(inner: R, limit: u64) -> Self {
        let mut decoder = GzipDecoder::new();
        decoder.set_limit(limit);
        Self::with_decoder(inner, decoder)
    }

    fn with_decoder(inner: R, decoder: GzipDecoder) -> Self {
        Self {
            inner,
            decoder,
            buf: vec![0u8; 32 * 1024].into_boxed_slice(),
            start: 0,
            end: 0,
            eof: false,
        }
    }

    /// The inner reader.
    pub const fn get_ref(&self) -> &R {
        &self.inner
    }

    /// The inner reader. Bytes that were read from it and not decoded are
    /// lost.
    pub fn into_inner(self) -> R {
        self.inner
    }
}

impl<R: Read> Read for GzipReader<R> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if out.is_empty() {
            return Ok(0);
        }
        loop {
            if self.start == self.end && !self.eof {
                let n = self.inner.read(&mut self.buf)?;
                if n == 0 {
                    self.eof = true;
                }
                self.start = 0;
                self.end = n;
            }
            let progress = self.decoder.feed(&self.buf[self.start..self.end], out)?;
            self.start += progress.consumed;
            if progress.written > 0 {
                return Ok(progress.written);
            }
            if self.eof && self.start == self.end {
                self.decoder.finish()?;
                return Ok(0);
            }
        }
    }
}

// --- Write adapter -----------------------------------------------------------

/// Input encoded before the output it gave is passed on.
const WRITE_CHUNK: usize = 16 * 1024;

/// A writer that writes what it takes to `W` as one gzip member.
///
/// Call [`finish`](Self::finish) at the end. A writer that is dropped before
/// leaves a truncated member, which a decoder refuses. Without a flush the
/// bytes are those of [`gzip::compress`](crate::gzip::compress).
///
/// A write takes at most 16 KiB. When `W` refuses, the write has taken nothing
/// and can be repeated: output that waits is kept and goes first.
///
/// ```
/// use std::io::{self, Write as _};
/// use thin_rust_deflate::{GzipWriter, Level, gzip};
///
/// let mut writer = GzipWriter::new(Vec::new(), Level::DEFAULT);
/// writer.write_all(b"over any writer")?;
/// assert_eq!(writer.finish()?, gzip::compress(b"over any writer", Level::DEFAULT));
/// # Ok::<(), io::Error>(())
/// ```
pub struct GzipWriter<W: Write> {
    inner: W,
    deflater: Deflater,
    crc: Crc32,
    size: u64,
    out: Vec<u8>,
    out_pos: usize,
}

/// Shows the encoder and leaves the inner writer out.
impl<W: Write> fmt::Debug for GzipWriter<W> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GzipWriter")
            .field("deflater", &self.deflater)
            .field("size", &self.size)
            .finish_non_exhaustive()
    }
}

impl<W: Write> GzipWriter<W> {
    /// A writer to `inner` at `level`. Nothing is written yet.
    pub fn new(inner: W, level: Level) -> Self {
        Self {
            inner,
            deflater: Deflater::new(level),
            crc: Crc32::new(),
            size: 0,
            out: HEADER.to_vec(),
            out_pos: 0,
        }
    }

    fn drain(&mut self) -> io::Result<()> {
        while self.out_pos < self.out.len() {
            match self.inner.write(&self.out[self.out_pos..]) {
                Ok(0) => return Err(io::Error::from(io::ErrorKind::WriteZero)),
                Ok(n) => self.out_pos += n,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) => return Err(error),
            }
        }
        self.out.clear();
        self.out_pos = 0;
        Ok(())
    }

    /// Writes the rest of the member, flushes the inner writer and returns it.
    ///
    /// # Errors
    ///
    /// The first error of the inner writer other than `Interrupted`, or
    /// `WriteZero` when it takes nothing. The member is then truncated.
    pub fn finish(mut self) -> io::Result<W> {
        self.deflater.finish(&mut self.out);
        let crc = self.crc.finalize();
        self.out.extend_from_slice(&crc.to_le_bytes());
        self.out
            .extend_from_slice(&(self.size as u32).to_le_bytes());
        self.drain()?;
        self.inner.flush()?;
        Ok(self.inner)
    }
}

impl<W: Write> Write for GzipWriter<W> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        if data.is_empty() {
            return Ok(0);
        }
        // An error here has consumed none of this call's input. Once a slice
        // is accepted, leave its output pending for the next call or flush.
        self.drain()?;
        let taken = data.len().min(WRITE_CHUNK);
        self.deflater.write(&data[..taken], &mut self.out);
        self.crc.update(&data[..taken]);
        self.size += taken as u64;
        Ok(taken)
    }

    /// Writes the output for all input taken so far, as
    /// [`Deflater::sync_flush`] does, and flushes the inner writer. A flush
    /// changes the bytes of the member.
    fn flush(&mut self) -> io::Result<()> {
        self.drain()?;
        self.deflater.sync_flush(&mut self.out);
        self.drain()?;
        self.inner.flush()
    }
}
