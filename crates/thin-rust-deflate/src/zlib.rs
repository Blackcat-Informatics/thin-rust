// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! One zlib stream (RFC 1950) without a preset dictionary.

use alloc::vec::Vec;

use crate::{Deflater, Error, ErrorKind, Inflater, Level, Status, deflate};

fn adler32(data: &[u8]) -> u32 {
    const MODULUS: u32 = 65_521;
    let (mut low, mut high) = (1_u32, 0_u32);
    // Even for all 255s, (n + 1) * 65520 + 255 * n * (n + 1) / 2 fits u32.
    for chunk in data.chunks(5552) {
        for &byte in chunk {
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
    // Each flag byte includes FCHECK so that the header is divisible by 31.
    let flags = match level.get() {
        0..=1 => 0x01,
        2..=5 => 0x5e,
        6 => 0x9c,
        _ => 0xda,
    };
    out.extend_from_slice(&[0x78, flags]);
    Deflater::for_slice(level).finish_with(data, &mut out);
    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}

/// Decodes exactly one zlib stream into at most `limit` bytes.
///
/// # Errors
///
/// Refuses invalid headers, preset dictionaries, malformed DEFLATE data,
/// matches outside the declared window, excess output, truncation, incorrect
/// Adler-32 checksums and trailing bytes. Offsets include the two header bytes.
pub fn decompress_with_limit(data: &[u8], limit: u64) -> Result<Vec<u8>, Error> {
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
    let mut inflater = Inflater::new();
    inflater.history_limit = 1 << (8 + (cmf >> 4));
    inflater.set_limit(limit);
    let mut out = Vec::new();
    let progress = inflater
        .feed_to_vec(payload, &mut out)
        .map_err(|error| Error::new(error.kind(), error.offset() + 2))?;
    if progress.status != Status::StreamEnd {
        return Err(truncated());
    }
    let end = 2 + progress.consumed - inflater.trailing_bytes().len();
    let (checksum, rest) = data[end..].split_first_chunk::<4>().ok_or_else(truncated)?;
    let stored = u32::from_be_bytes(*checksum);
    let computed = adler32(&out);
    if stored != computed {
        return Err(Error::new(
            ErrorKind::AdlerMismatch { stored, computed },
            end as u64,
        ));
    }
    if !rest.is_empty() {
        return Err(Error::new(ErrorKind::TrailingData, end as u64 + 4));
    }
    Ok(out)
}
