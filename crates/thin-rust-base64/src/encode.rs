// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Writing base64 text.

use crate::Base64Error;

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// The alphabet of section 5, which a URL and a file name carry unescaped.
const URL_ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// The four characters of 24 bits.
#[inline]
fn digits(alphabet: &[u8; 64], bits: u32) -> [u8; 4] {
    [18, 12, 6, 0].map(|shift| alphabet[(bits >> shift) as usize & 63])
}

/// Writes each whole group of three bytes as four characters.
#[inline]
fn whole_groups(alphabet: &[u8; 64], groups: &[[u8; 3]], quads: &mut [[u8; 4]]) {
    for (&[first, second, third], text) in groups.iter().zip(quads) {
        *text = digits(alphabet, u32::from_be_bytes([0, first, second, third]));
    }
}

/// The four characters of a last group of one or two bytes, with zero bits
/// for the bytes it lacks.
#[inline]
fn short_group(alphabet: &[u8; 64], first: u8, second: Option<u8>) -> [u8; 4] {
    let bits = u32::from_be_bytes([0, first, second.unwrap_or(0), 0]);
    digits(alphabet, bits)
}

/// The first `needed` bytes of `output`.
#[inline]
fn front(output: &mut [u8], needed: usize) -> Result<&mut [u8], Base64Error> {
    let available = output.len();
    output
        .get_mut(..needed)
        .ok_or(Base64Error::OutputTooShort { needed, available })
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
    let output = front(output, needed)?;
    let (quads, _) = output.as_chunks_mut::<4>();
    let (groups, tail) = bytes.as_chunks::<3>();
    whole_groups(ALPHABET, groups, quads);
    if let (Some(&first), Some(last)) = (tail.first(), quads.last_mut()) {
        let second = tail.get(1).copied();
        *last = short_group(ALPHABET, first, second);
        last[3] = b'=';
        if second.is_none() {
            last[2] = b'=';
        }
    }
    Ok(needed)
}

/// The number of bytes of unpadded text for `len` bytes, or `None` when that
/// number does not fit in `usize`.
#[must_use]
pub const fn encoded_url_len(len: usize) -> Option<usize> {
    // A last group of one byte takes two characters and of two bytes three.
    let tail = match len % 3 {
        0 => 0,
        rest => rest + 1,
    };
    match (len / 3).checked_mul(4) {
        Some(whole) => whole.checked_add(tail),
        None => None,
    }
}

/// Writes the unpadded base64 text of `bytes` in the URL and filename safe
/// alphabet of RFC 4648 section 5, with no line breaks, to the front of
/// `output` and returns its length. The text is ASCII.
///
/// ```
/// use thin_rust_base64::encode_url_to_slice;
///
/// let mut text = [0; 3];
/// assert_eq!(encode_url_to_slice(&[0xfb, 0xff], &mut text), Ok(3));
/// assert_eq!(&text, b"-_8");
/// ```
///
/// # Errors
///
/// [`Base64Error::OutputTooShort`] when `output` is shorter than the text, and
/// [`Base64Error::LengthOverflow`] when the text length exceeds `usize`.
/// Nothing is written in either case.
pub fn encode_url_to_slice(bytes: &[u8], output: &mut [u8]) -> Result<usize, Base64Error> {
    let needed = encoded_url_len(bytes.len()).ok_or(Base64Error::LengthOverflow)?;
    let output = front(output, needed)?;
    let (quads, end) = output.as_chunks_mut::<4>();
    let (groups, tail) = bytes.as_chunks::<3>();
    whole_groups(URL_ALPHABET, groups, quads);
    if let Some(&first) = tail.first() {
        let text = short_group(URL_ALPHABET, first, tail.get(1).copied());
        end.copy_from_slice(&text[..end.len()]);
    }
    Ok(needed)
}
