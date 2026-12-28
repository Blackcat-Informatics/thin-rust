// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Independent work on fixed spans of one gzip member.

use alloc::vec::Vec;
use core::num::NonZeroUsize;
use thin_rust_crc32::Crc32;

use super::{Deflater, HEADER, Level};

#[derive(Debug)]
struct Band {
    encoder: Deflater,
    packed: Vec<u8>,
    crc: u32,
    len: usize,
}

impl Band {
    fn encode(&mut self, data: &[u8], start: usize, end: usize, chunk: usize) {
        self.packed.clear();
        self.len = end - start;
        let part = &data[start..end];
        self.crc = Crc32::checksum(part);
        if data.is_empty() {
            self.encoder.chunk(&[], &[], true, &mut self.packed);
        }
        for (i, bytes) in part.chunks(chunk).enumerate() {
            let at = start + i * chunk;
            self.encoder.chunk(
                &data[..at],
                bytes,
                at + bytes.len() == data.len(),
                &mut self.packed,
            );
        }
    }
}

/// A reusable encoder of a single gzip member in fixed-size chunks.
///
/// Each chunk can refer to the preceding 32 KiB. Chunk size and level
/// determine the bytes. Worker count and scheduling have no effect.
/// Each worker retains one [`Deflater`] and space for its compressed
/// share of the input. Drop the encoder to release these buffers.
#[derive(Debug)]
pub struct ChunkEncoder {
    level: Level,
    chunk: NonZeroUsize,
    bands: Vec<Band>,
}

impl ChunkEncoder {
    /// Set the level and number of uncompressed bytes per chunk.
    /// A larger chunk amortizes the cost of rebuilding the match history.
    #[must_use]
    pub const fn new(level: Level, chunk: NonZeroUsize) -> Self {
        Self {
            level,
            chunk,
            bands: Vec::new(),
        }
    }

    fn prepare(&mut self, count: usize) -> &mut [Band] {
        if self.bands.len() < count {
            self.bands.resize_with(count, || Band {
                encoder: Deflater::new(self.level),
                packed: Vec::new(),
                crc: 0,
                len: 0,
            });
        }
        &mut self.bands[..count]
    }

    /// Append one member on the calling thread.
    ///
    /// # Panics
    ///
    /// If a compressed buffer would exceed `isize::MAX` bytes.
    pub fn compress_into(&mut self, data: &[u8], out: &mut Vec<u8>) {
        let chunk = self.chunk.get();
        let bands = self.prepare(1);
        bands[0].encode(data, 0, data.len(), chunk);
        assemble(bands, data.len(), out);
    }

    /// Append the same member as [`Self::compress_into`] with at most
    /// `workers` threads including the caller. Supply a host thread budget.
    ///
    /// # Errors
    ///
    /// Returns the operating system error if a thread cannot start.
    /// The destination remains unchanged.
    ///
    /// # Panics
    ///
    /// If a compressed buffer would exceed `isize::MAX` bytes or a worker panics.
    #[cfg(all(feature = "std", not(target_family = "wasm")))]
    pub fn compress_parallel_into(
        &mut self,
        data: &[u8],
        out: &mut Vec<u8>,
        workers: NonZeroUsize,
    ) -> std::io::Result<()> {
        let chunk = self.chunk.get();
        let chunks = data.len().div_ceil(chunk).max(1);
        let per = chunks.div_ceil(workers.get());
        let bands = self.prepare(chunks.div_ceil(per));
        super::run_workers(bands.iter_mut().enumerate(), |(i, band)| {
            let start = i * per * chunk;
            let end = start
                .saturating_add(per.saturating_mul(chunk))
                .min(data.len());
            band.encode(data, start, end, chunk);
            Ok(())
        })?;
        assemble(bands, data.len(), out);
        Ok(())
    }
}

fn assemble(bands: &[Band], len: usize, out: &mut Vec<u8>) {
    out.extend_from_slice(&HEADER);
    let mut crc = 0;
    for band in bands {
        out.extend_from_slice(&band.packed);
        crc = Crc32::combine(crc, band.crc, band.len as u64);
    }
    out.extend_from_slice(&crc.to_le_bytes());
    out.extend_from_slice(&(len as u32).to_le_bytes());
}
