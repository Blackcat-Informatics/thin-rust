// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use crate::{Decoder, Encoder, Error, ErrorKind, Status};
use alloc::vec::Vec;
use std::io::{self, BufRead, Read, Write};

impl From<Error> for io::Error {
    fn from(value: Error) -> Self {
        let kind = match value.kind {
            ErrorKind::Truncated => io::ErrorKind::UnexpectedEof,
            ErrorKind::Parameter | ErrorKind::State => io::ErrorKind::InvalidInput,
            ErrorKind::Storage => io::ErrorKind::OutOfMemory,
            _ => io::ErrorKind::InvalidData,
        };
        Self::new(kind, value)
    }
}

/// Decode a buffered source. Read to EOF to check the final frame.
#[derive(Debug)]
pub struct Reader<'a, R> {
    source: R,
    decoder: Decoder<'a>,
    drain: bool,
}
impl<'a, R: BufRead> Reader<'a, R> {
    /// Take ownership of a fresh decoder and buffered source.
    pub fn new(source: R, decoder: Decoder<'a>) -> Self {
        Self {
            source,
            decoder,
            drain: false,
        }
    }
}
impl<R: BufRead> Read for Reader<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        loop {
            let data = if self.drain {
                &[][..]
            } else {
                self.source.fill_buf()?
            };
            if data.is_empty() && !self.drain {
                self.decoder.finish()?;
                return Ok(0);
            }
            let progress = self.decoder.feed(data, buf)?;
            if !self.drain {
                self.source.consume(progress.consumed);
            }
            self.drain = progress.status == Status::Output;
            if progress.written > 0 {
                return Ok(progress.written);
            }
        }
    }
}

/// Streaming compressor. Call finish explicitly. Dropping a writer abandons pending data.
#[derive(Debug)]
pub struct Writer<'a, W> {
    sink: W,
    encoder: Encoder<'a>,
    buffer: Vec<u8>,
    failed: bool,
}
impl<'a, W: Write> Writer<'a, W> {
    /// Use a fresh encoder and an output sink.
    pub fn new(sink: W, encoder: Encoder<'a>) -> Self {
        Self {
            sink,
            encoder,
            buffer: Vec::new(),
            failed: false,
        }
    }
    fn check(&self) -> io::Result<()> {
        if self.failed {
            Err(io::Error::other("previous Zstandard write failed"))
        } else {
            Ok(())
        }
    }
    /// Write the last block and return the sink.
    ///
    /// # Errors
    /// Propagates codec and sink failures.
    pub fn finish(mut self) -> io::Result<W> {
        self.check()?;
        self.encoder.finish(&mut self.buffer)?;
        self.sink.write_all(&self.buffer)?;
        Ok(self.sink)
    }
}
impl<W: Write> Write for Writer<'_, W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.check()?;
        let n = buf.len().min(crate::BLOCK);
        self.failed = true;
        self.encoder.write(&buf[..n], &mut self.buffer)?;
        self.sink.write_all(&self.buffer)?;
        self.buffer.clear();
        self.failed = false;
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.check()?;
        self.failed = true;
        self.encoder.flush_frame(&mut self.buffer)?;
        self.sink.write_all(&self.buffer)?;
        self.buffer.clear();
        self.sink.flush()?;
        self.failed = false;
        Ok(())
    }
}
