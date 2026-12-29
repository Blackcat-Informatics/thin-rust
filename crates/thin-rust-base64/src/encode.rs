// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Writing base64 text.

use crate::Base64Error;

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// The four characters of 24 bits.
#[inline]
fn digits(bits: u32) -> [u8; 4] {
    [18, 12, 6, 0].map(|shift| ALPHABET[(bits >> shift) as usize & 63])
}

/// The number of bytes of text for `len` bytes, or `None` when that number
/// does not fit in `usize`.
#[must_use]
pub const fn encoded_len(len: usize) -> Option<usize> {
    len.div_ceil(3).checked_mul(4)
}

/// Writes the padded base64 text of `bytes`, with no line breaks, to the
/// front of `output` and returns its length. The text is ASCII.
///
/// # Errors
///
/// [`Base64Error::OutputTooShort`] when `output` is shorter than the text, and
/// [`Base64Error::LengthOverflow`] when the text length exceeds `usize`.
/// Nothing is written in either case.
pub fn encode_to_slice(bytes: &[u8], output: &mut [u8]) -> Result<usize, Base64Error> {
    let needed = encoded_len(bytes.len()).ok_or(Base64Error::LengthOverflow)?;
    let available = output.len();
    let output = output
        .get_mut(..needed)
        .ok_or(Base64Error::OutputTooShort { needed, available })?;
    let (quads, _) = output.as_chunks_mut::<4>();
    let (groups, tail) = bytes.as_chunks::<3>();
    for (&[first, second, third], text) in groups.iter().zip(quads.iter_mut()) {
        *text = digits(u32::from_be_bytes([0, first, second, third]));
    }
    if let (Some(&first), Some(last)) = (tail.first(), quads.last_mut()) {
        let second = tail.get(1);
        let padded = [0, first, second.copied().unwrap_or(0), 0];
        *last = digits(u32::from_be_bytes(padded));
        last[3] = b'=';
        if second.is_none() {
            last[2] = b'=';
        }
    }
    Ok(needed)
}
