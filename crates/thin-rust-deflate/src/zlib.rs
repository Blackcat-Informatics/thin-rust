// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! One zlib stream (RFC 1950) without a preset dictionary.

use alloc::vec::Vec;

use crate::{Deflater, Error, ErrorKind, Inflater, Level, Status, UnfinishedStream, deflate};

#[expect(
    clippy::cast_possible_truncation,
    reason = "each chunk holds at most 5552 bytes"
)]
fn adler32(data: &[u8]) -> u32 {
    const MODULUS: u32 = 65_521;
    const LANES: usize = if cfg!(target_feature = "avx2") { 16 } else { 8 };
    let (mut low, mut high) = (1_u32, 0_u32);
    // The worst high sum (n + 1) * 65520 + 255 * n * (n + 1) / 2 fits u32.
    for chunk in data.chunks(5552) {
        let (rows, tail) = chunk.as_chunks::<LANES>();
        let mut sums = [0_u32; LANES];
        let mut prior = [0_u32; LANES];
        for row in rows {
            for i in 0..LANES {
                prior[i] += sums[i];
                sums[i] += u32::from(row[i]);
            }
        }
        // Each byte contributes once per following position, including its
        // own. Count complete rows first and the rest of its row second.
        for (i, weight) in (1..=LANES as u32).rev().enumerate() {
            high += LANES as u32 * prior[i] + weight * sums[i];
        }
        high += low * (rows.len() * LANES) as u32;
        low += sums.iter().sum::<u32>();
        for &byte in tail {
            low += u32::from(byte);
            high += low;
        }
        low %= MODULUS;
        high %= MODULUS;
    }
    (high << 16) | low
}

/// Compresses a slice with a 32 KiB window and an Adler-32 trailer.
#[must_use]
pub fn compress(data: &[u8], level: Level) -> Vec<u8> {
    let mut out = Vec::with_capacity(deflate::output_capacity(data.len(), level, 6));
    write_stream(&mut Deflater::for_slice(level), data, &mut out);
    out
}

/// The maximum space for one zlib stream, or `None` on overflow.
#[must_use]
pub const fn compress_bound(input_len: usize) -> Option<usize> {
    match deflate::compress_bound(input_len) {
        Some(n) => n.checked_add(6),
        None => None,
    }
}

/// Append an independent zlib stream to `out`, reusing the encoder buffers.
/// The encoder ends finished. Reserve [`compress_bound`] bytes for the stream.
///
/// # Errors
///
/// Returns [`UnfinishedStream`] without changing either argument if the
/// current stream has started and has yet to finish.
///
/// # Panics
///
/// If the destination length would exceed `isize::MAX`.
pub fn append_stream(
    encoder: &mut Deflater,
    data: &[u8],
    out: &mut Vec<u8>,
) -> Result<(), UnfinishedStream> {
    encoder.begin_member()?;
    write_stream(encoder, data, out);
    Ok(())
}

fn write_stream(encoder: &mut Deflater, data: &[u8], out: &mut Vec<u8>) {
    // Each flag byte includes FCHECK so that the header is divisible by 31.
    let flags = match encoder.level().get() {
        0..=1 => 0x01,
        2..=5 => 0x5e,
        6 => 0x9c,
        _ => 0xda,
    };
    out.extend_from_slice(&[0x78, flags]);
    encoder.finish_with(data, out);
    out.extend_from_slice(&adler32(data).to_be_bytes());
}

/// Decodes exactly one zlib stream into at most `limit` bytes.
///
/// # Errors
///
/// Refuses invalid headers, preset dictionaries, malformed DEFLATE data,
/// matches outside the declared window, excess output, truncation, incorrect
/// Adler-32 checksums and trailing bytes. Offsets include the two header bytes.
pub fn decompress_with_limit(data: &[u8], limit: u64) -> Result<Vec<u8>, Error> {
    let mut out = Vec::new();
    ZlibDecoder::default().decompress_into(data, &mut out, limit)?;
    Ok(out)
}

/// Reusable window and code tables for independent zlib streams.
#[derive(Debug, Default)]
pub struct ZlibDecoder {
    inflater: Option<Inflater>,
}

impl ZlibDecoder {
    /// Append one verified stream to `out`. The limit counts only new bytes.
    /// Reuse the decoder after either success or failure.
    ///
    /// # Errors
    ///
    /// Returns the errors of [`decompress_with_limit`]. On error the previous
    /// contents of `out` remain intact and no new bytes remain in it.
    pub fn decompress_into(
        &mut self,
        data: &[u8],
        out: &mut Vec<u8>,
        limit: u64,
    ) -> Result<(), Error> {
        let start = out.len();
        let result = self.decode(data, out, limit, start);
        if result.is_err() {
            out.truncate(start);
        }
        result
    }

    fn decode(
        &mut self,
        data: &[u8],
        out: &mut Vec<u8>,
        limit: u64,
        start: usize,
    ) -> Result<(), Error> {
        let truncated = || Error::new(ErrorKind::Truncated, data.len() as u64);
        let &[cmf, flags, ref payload @ ..] = data else {
            return Err(truncated());
        };
        if cmf & 15 != 8 || cmf >> 4 > 7 {
            return Err(Error::new(ErrorKind::InvalidZlibHeader, 0));
        }
        if !u16::from_be_bytes([cmf, flags]).is_multiple_of(31) {
            return Err(Error::new(ErrorKind::InvalidZlibHeader, 1));
        }
        if flags & 0x20 != 0 {
            return Err(Error::new(ErrorKind::PresetDictionary, 1));
        }
        let inflater = self.inflater.get_or_insert_with(Inflater::new);
        inflater.reset();
        inflater.history_limit = 1 << (8 + (cmf >> 4));
        inflater.set_limit(limit);
        let progress = inflater
            .feed_to_vec(payload, out)
            .map_err(|error| Error::new(error.kind(), error.offset() + 2))?;
        if progress.status != Status::StreamEnd {
            return Err(truncated());
        }
        let end = 2 + progress.consumed - inflater.trailing_bytes().len();
        let (checksum, rest) = data[end..].split_first_chunk::<4>().ok_or_else(truncated)?;
        let stored = u32::from_be_bytes(*checksum);
        let computed = adler32(&out[start..]);
        if stored != computed {
            return Err(Error::new(
                ErrorKind::AdlerMismatch { stored, computed },
                end as u64,
            ));
        }
        if !rest.is_empty() {
            return Err(Error::new(ErrorKind::TrailingData, end as u64 + 4));
        }
        Ok(())
    }
}
