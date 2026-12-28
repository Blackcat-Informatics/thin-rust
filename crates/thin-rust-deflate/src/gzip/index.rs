// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Seek points in a validated gzip file, including inside a DEFLATE block.

use alloc::vec::Vec;
use core::{fmt, num::NonZeroUsize};

use super::{Error, ErrorKind, GzipDecoder, Sink, Status};

struct Skip {
    count: usize,
    limit: usize,
}

impl Sink for Skip {
    fn put(&mut self, bytes: &[u8]) -> usize {
        let n = bytes.len().min(self.limit - self.count);
        self.count += n;
        n
    }

    fn written(&self) -> usize {
        self.count
    }
}

/// An in-memory seek index for one borrowed, verified gzip file.
///
/// Building the index takes one sequential pass. A checkpoint holds at
/// most 32 KiB of history plus decoder state and code tables. Reads start
/// from the nearest preceding checkpoint, even inside a member or block.
pub struct GzipIndex<'a> {
    data: &'a [u8],
    points: Vec<GzipDecoder>,
    len: u64,
}

impl fmt::Debug for GzipIndex<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GzipIndex")
            .field("len", &self.len)
            .field("checkpoints", &self.points.len())
            .finish_non_exhaustive()
    }
}

impl<'a> GzipIndex<'a> {
    /// Validate every member under a single output limit and retain a
    /// checkpoint after each `spacing` bytes of output or a little later
    /// to include pending bytes. The minimum spacing is 128 KiB.
    ///
    /// # Errors
    ///
    /// Returns the errors and byte offsets of [`super::decompress_with_limit`].
    /// No index is returned until all member trailers pass.
    pub fn new(data: &'a [u8], limit: u64, spacing: NonZeroUsize) -> Result<Self, Error> {
        let mut decoder = GzipDecoder::new();
        decoder.set_limit(limit);
        let mut points = Vec::new();
        let mut rest = data;
        loop {
            let mut sink = Skip {
                count: 0,
                limit: spacing.get().max(128 * 1024),
            };
            let step = decoder.feed_sink(rest, &mut sink)?;
            rest = &rest[step.consumed..];
            if step.status == Status::NeedsInput {
                break;
            }
            // OutputFull can leave a decoded suffix in the window. Count it
            // and finish any symbols already in the bit buffer before saving.
            decoder.feed_sink(
                &[],
                &mut Skip {
                    count: 0,
                    limit: usize::MAX,
                },
            )?;
            let mut point = decoder.clone();
            point.inflater.pack_history();
            points.push(point);
        }
        decoder.finish()?;
        Ok(Self {
            data,
            points,
            len: decoder.total_out(),
        })
    }

    /// Total validated length in uncompressed bytes across all members.
    #[must_use]
    pub const fn len(&self) -> u64 {
        self.len
    }

    /// Whether all members have empty payloads.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    fn count(&self, offset: u64, room: usize) -> usize {
        usize::try_from(self.len.saturating_sub(offset))
            .unwrap_or(usize::MAX)
            .min(room)
    }

    /// Read up to `out.len()` uncompressed bytes at `offset`. Returns zero
    /// at or past the end. Bytes beyond the returned count stay untouched.
    ///
    /// # Errors
    ///
    /// Propagates a decoder error if replay fails.
    pub fn read_at(&self, offset: u64, out: &mut [u8]) -> Result<usize, Error> {
        let n = self.count(offset, out.len());
        if n == 0 {
            return Ok(0);
        }
        let before = self.points.partition_point(|p| p.total_out() <= offset);
        let mut decoder = if before == 0 {
            GzipDecoder::new()
        } else {
            let mut saved = self.points[before - 1].clone();
            saved.inflater.unpack_history();
            saved
        };
        // Input positions come from the same borrowed slice.
        let mut rest = &self.data[decoder.total_in as usize..];
        while decoder.total_out() < offset {
            let limit = usize::try_from(offset - decoder.total_out()).unwrap_or(usize::MAX);
            let step = decoder.feed_sink(rest, &mut Skip { count: 0, limit })?;
            if step.written == 0 {
                return Err(Error::new(ErrorKind::Truncated, decoder.total_in));
            }
            rest = &rest[step.consumed..];
        }
        if decoder.feed(rest, &mut out[..n])?.written != n {
            return Err(Error::new(ErrorKind::Truncated, decoder.total_in));
        }
        Ok(n)
    }

    /// Read as [`Self::read_at`] with at most `workers` threads including
    /// the caller. Split at checkpoints so workers never repeat a seek.
    ///
    /// # Errors
    ///
    /// Returns a thread creation or decode error. Discard the destination
    /// on failure because a worker may have filled its part.
    ///
    /// # Panics
    ///
    /// If a worker panics.
    #[cfg(all(feature = "std", not(target_family = "wasm")))]
    pub fn read_parallel_at(
        &self,
        offset: u64,
        out: &mut [u8],
        workers: NonZeroUsize,
    ) -> std::io::Result<usize> {
        let n = self.count(offset, out.len());
        if n == 0 {
            return Ok(0);
        }
        let end = offset + n as u64;
        let start = self.points.partition_point(|p| p.total_out() <= offset);
        let stop = self.points.partition_point(|p| p.total_out() < end);
        let interior = &self.points[start..stop];
        let stride = (interior.len() + 1).div_ceil(workers.get());
        let cuts = interior
            .iter()
            .skip(stride - 1)
            .step_by(stride)
            .map(GzipDecoder::total_out)
            .chain(core::iter::once(end));
        let mut jobs = Vec::new();
        let mut tail = &mut out[..n];
        let mut at = offset;
        for cut in cuts {
            let (part, rest) = tail.split_at_mut((cut - at) as usize);
            jobs.push((at, part));
            at = cut;
            tail = rest;
        }
        super::run_workers(jobs.into_iter(), |(at, part)| {
            self.read_at(at, part)?;
            Ok(())
        })?;
        Ok(n)
    }
}
