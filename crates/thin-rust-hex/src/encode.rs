// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Rendering bytes as digits.

use core::fmt::{self, Alignment, Display, Formatter, Write as _};

#[cfg(feature = "std")]
use std::string::String;

use crate::{HexBackend, HexError, kernel};

/// The longest input, in bytes, encoded inline at the call site by the
/// compare-select loop without consulting
/// [`HexBackend::selected`]: the length of a SHA-256 or BLAKE3 digest.
pub const SHORT_MAX: usize = 32;

/// Input bytes rendered per `write_str` by [`Lower`] and [`Upper`].
const CHUNK: usize = 128;

/// The digit of nibble `n` (`0..16`), as comparisons only.
///
/// `n + b'0'` is the digit for `n <= 9`; the lowercase letters start 39 bytes
/// after `b'9' + 1` and the uppercase ones 7, so a nibble above 9 adds that
/// much more. The comparison yields a `0x00`/`0xFF` byte and the addend is
/// selected by masking, with no branch, so a loop over nibbles lowers to
/// packed byte compares and adds.
#[inline]
const fn digit<const UPPER: bool>(n: u8) -> u8 {
    let letter = ((n > 9) as u8).wrapping_neg();
    let addend = if UPPER {
        b'A' - b'9' - 1
    } else {
        b'a' - b'9' - 1
    };
    n + b'0' + (letter & addend)
}

/// The compare-select loop: `output` holds at least `2 * input.len()` bytes.
#[inline]
fn encode_scalar<const UPPER: bool>(input: &[u8], output: &mut [u8]) {
    let (pairs, _) = output.as_chunks_mut::<2>();
    for (pair, &byte) in pairs.iter_mut().zip(input) {
        *pair = [digit::<UPPER>(byte >> 4), digit::<UPPER>(byte & 0x0f)];
    }
}

/// The portable encoder behind [`HexBackend::Portable`], and the tail of every
/// vector kernel: `output` must be exactly twice as long as `input`.
pub(crate) fn encode_portable(input: &[u8], output: &mut [u8], upper: bool) {
    debug_assert_eq!(output.len(), 2 * input.len());
    if upper {
        encode_scalar::<true>(input, output);
    } else {
        encode_scalar::<false>(input, output);
    }
}

/// The length switch: short inputs inline, longer ones on the selected path.
/// `output` is exactly twice as long as `input`.
#[inline]
pub(crate) fn encode_bytes<const UPPER: bool>(input: &[u8], output: &mut [u8]) {
    debug_assert_eq!(output.len(), 2 * input.len());
    if input.len() <= SHORT_MAX {
        encode_scalar::<UPPER>(input, output);
    } else {
        encode_long(input, output, UPPER);
    }
}

/// A long input on the path of [`HexBackend::selected`].
///
/// Selection asks for each path of this target in turn. Without the `std`
/// feature, and for wasm, the answer is a constant of the build. With it, the
/// answer for each path asked is one relaxed load of what the standard
/// library detected.
fn encode_long(input: &[u8], output: &mut [u8], upper: bool) {
    let encode = kernel::encoder(HexBackend::selected()).unwrap_or(encode_portable);
    encode(input, output, upper);
}

/// A byte string rendered as lowercase base16 by [`Display`].
///
/// Construct it with any byte slice, including a `&[u8; N]` or a digest
/// array, which coerce: `Lower(&digest)`. Formatter width, fill, alignment and
/// precision apply to the rendered characters as they do to a `str`.
/// Rendering never allocates and does not panic: the digits are produced in a
/// stack buffer of 256 bytes and handed to the formatter one `write_str` per
/// 128 input bytes. The one failure is that of the formatter's own writer.
///
/// ```
/// use thin_rust_hex::Lower;
///
/// assert_eq!(format!("{}", Lower(&[0xc3, 0xa9])), "c3a9");
/// assert_eq!(format!("{:.<6}", Lower(&[0xc3, 0xa9])), "c3a9..");
/// assert_eq!(format!("{:.3}", Lower(&[0xc3, 0xa9])), "c3a");
/// ```
#[derive(Clone, Copy, Debug)]
pub struct Lower<'a>(pub &'a [u8]);

/// A byte string rendered as uppercase base16 by [`Display`]: [`Lower`]'s
/// rendering with `A`–`F` for 10–15, at the same cost.
///
/// ```
/// assert_eq!(format!("%{}", thin_rust_hex::Upper(&[0x2f])), "%2F");
/// ```
#[derive(Clone, Copy, Debug)]
pub struct Upper<'a>(pub &'a [u8]);

impl Display for Lower<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        render::<false>(f, self.0)
    }
}

impl Display for Upper<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        render::<true>(f, self.0)
    }
}

/// `str` formatting semantics over the rendering of `bytes`: precision caps
/// the characters written, width pads what remains, left-aligned unless the
/// formatter says otherwise.
fn render<const UPPER: bool>(f: &mut Formatter<'_>, bytes: &[u8]) -> fmt::Result {
    if f.width().is_none() && f.precision().is_none() {
        return write_chars::<UPPER>(f, bytes, usize::MAX);
    }
    let total = bytes.len().saturating_mul(2);
    let shown = f
        .precision()
        .map_or(total, |precision| total.min(precision));
    let padding = f.width().map_or(0, |width| width.saturating_sub(shown));
    let (before, after) = match f.align() {
        None | Some(Alignment::Left) => (0, padding),
        Some(Alignment::Right) => (padding, 0),
        Some(Alignment::Center) => (padding / 2, padding - padding / 2),
    };
    let fill = f.fill();
    for _ in 0..before {
        f.write_char(fill)?;
    }
    write_chars::<UPPER>(f, bytes, shown)?;
    for _ in 0..after {
        f.write_char(fill)?;
    }
    Ok(())
}

/// Writes the first `limit` characters of the rendering of `bytes`.
fn write_chars<const UPPER: bool>(
    f: &mut impl fmt::Write,
    bytes: &[u8],
    mut limit: usize,
) -> fmt::Result {
    let mut buffer = [0u8; 2 * CHUNK];
    for chunk in bytes.chunks(CHUNK) {
        if limit == 0 {
            break;
        }
        let text = kernel::encode_text::<UPPER>(chunk, &mut buffer[..2 * chunk.len()]);
        // Every character is one ASCII byte, so any prefix is a `str`.
        let (shown, _) = text.split_at(text.len().min(limit));
        f.write_str(shown)?;
        limit -= shown.len();
    }
    Ok(())
}

/// `bytes` as an owned lowercase base16 string of exactly `2 * bytes.len()`
/// characters; empty for an empty slice. Leading zero bytes keep their two
/// digits.
///
/// Makes one allocation, of the exact length, and none for an empty slice.
/// Needs the `std` feature.
///
/// # Panics
///
/// When the text would exceed [`isize::MAX`] bytes, which is the capacity
/// overflow of [`encode_into`].
///
/// ```
/// assert_eq!(thin_rust_hex::encode(&[0x00, 0x0f, 0xff]), "000fff");
/// assert_eq!(thin_rust_hex::encode(&[]), "");
/// ```
#[cfg(feature = "std")]
#[must_use]
pub fn encode(bytes: &[u8]) -> String {
    encode_owned::<false>(bytes)
}

/// `bytes` as an owned uppercase base16 string: [`encode`] with `A`–`F`, at
/// the same cost. Needs the `std` feature.
///
/// # Panics
///
/// As [`encode`] does.
///
/// ```
/// assert_eq!(thin_rust_hex::encode_upper(&[0x00, 0x0f, 0xff]), "000FFF");
/// ```
#[cfg(feature = "std")]
#[must_use]
pub fn encode_upper(bytes: &[u8]) -> String {
    encode_owned::<true>(bytes)
}

#[cfg(feature = "std")]
#[inline]
fn encode_owned<const UPPER: bool>(bytes: &[u8]) -> String {
    kernel::encode_string::<UPPER>(bytes)
}

/// Appends the lowercase base16 rendering of `bytes` to `out`, for a caller
/// building one string out of several parts.
///
/// Reserves room for `2 * bytes.len()` characters at once, so it makes at most
/// one allocation and none when `out` has the room. As [`String::reserve`]
/// does, it can take more room than the text needs. Needs the `std` feature.
///
/// # Panics
///
/// As [`String::reserve`] does, when the new capacity exceeds [`isize::MAX`]
/// bytes.
///
/// ```
/// let mut label = String::from("sha256:");
/// thin_rust_hex::encode_into(&[0xab, 0x01], &mut label);
/// assert_eq!(label, "sha256:ab01");
/// ```
#[cfg(feature = "std")]
pub fn encode_into(bytes: &[u8], out: &mut String) {
    append::<false>(bytes, out);
}

/// Appends the uppercase base16 rendering of `bytes` to `out`: [`encode_into`]
/// with `A`–`F`, at the same cost. Needs the `std` feature.
///
/// # Panics
///
/// As [`encode_into`] does.
///
/// ```
/// let mut triplet = String::from("%");
/// thin_rust_hex::encode_upper_into(&[0x2f], &mut triplet);
/// assert_eq!(triplet, "%2F");
/// ```
#[cfg(feature = "std")]
pub fn encode_upper_into(bytes: &[u8], out: &mut String) {
    append::<true>(bytes, out);
}

#[cfg(feature = "std")]
#[inline]
fn append<const UPPER: bool>(bytes: &[u8], out: &mut String) {
    out.reserve(2 * bytes.len());
    if bytes.len() < 256 {
        // Writing to a String always succeeds.
        let _ = write_chars::<UPPER>(out, bytes, usize::MAX);
    } else {
        append_long::<UPPER>(bytes, out);
    }
}

/// Keep the larger scratch buffer off the short append path.
#[cfg(feature = "std")]
#[inline(never)]
fn append_long<const UPPER: bool>(bytes: &[u8], out: &mut String) {
    let mut buffer = [0; 1024];
    for chunk in bytes.chunks(buffer.len() / 2) {
        out.push_str(kernel::encode_text::<UPPER>(
            chunk,
            &mut buffer[..2 * chunk.len()],
        ));
    }
}

/// Writes the lowercase base16 rendering of `bytes` into the first
/// `2 * bytes.len()` bytes of `out` and returns them as text, for a caller
/// rendering into a fixed buffer or a byte sink. Any bytes of `out` after
/// them stay as they are. Allocates nothing and does not panic.
///
/// # Errors
///
/// [`HexError::OutputTooShort`], writing nothing, when `out` is shorter than
/// `2 * bytes.len()`.
///
/// ```
/// let mut buffer = [0u8; 8];
/// assert_eq!(thin_rust_hex::encode_to_slice(&[0xc3, 0xa9], &mut buffer), Ok("c3a9"));
/// ```
pub fn encode_to_slice<'o>(bytes: &[u8], out: &'o mut [u8]) -> Result<&'o str, HexError> {
    encode_slice::<false>(bytes, out)
}

/// [`encode_to_slice`] with `A`–`F`, at the same cost.
///
/// # Errors
///
/// [`HexError::OutputTooShort`], writing nothing, when `out` is shorter than
/// `2 * bytes.len()`.
///
/// ```
/// let mut buffer = [0u8; 2];
/// assert_eq!(thin_rust_hex::encode_upper_to_slice(&[0x7f], &mut buffer), Ok("7F"));
/// ```
pub fn encode_upper_to_slice<'o>(bytes: &[u8], out: &'o mut [u8]) -> Result<&'o str, HexError> {
    encode_slice::<true>(bytes, out)
}

/// The two lowercase digits of one byte, high nibble first, as ASCII: the
/// form for a caller that writes one escaped byte at a time, such as the
/// `\u00xx` of a JSON string. Allocates nothing and does not panic.
///
/// ```
/// assert_eq!(thin_rust_hex::byte_digits(0xc3), *b"c3");
/// ```
#[must_use]
#[inline]
pub const fn byte_digits(byte: u8) -> [u8; 2] {
    pair(alphabet(false), byte)
}

/// [`byte_digits`] with `A`–`F`, at the same cost: the digits of a
/// quoted-printable `=7F` and of a percent-encoding triplet.
///
/// ```
/// assert_eq!(thin_rust_hex::byte_digits_upper(0x7f), *b"7F");
/// ```
#[must_use]
#[inline]
pub const fn byte_digits_upper(byte: u8) -> [u8; 2] {
    pair(alphabet(true), byte)
}

/// The base16 alphabet, RFC 4648 §8's in upper case and with `a`–`f` for
/// 10–15 otherwise: the lookup table of the vector kernels and of the
/// single-byte form.
pub(crate) const fn alphabet(upper: bool) -> &'static [u8; 16] {
    if upper {
        b"0123456789ABCDEF"
    } else {
        b"0123456789abcdef"
    }
}

/// The digits of one byte from a table. One byte at a time, two loads cost
/// less than the comparisons of [`digit`], which pay where a loop over many
/// bytes lowers to packed operations.
#[inline]
const fn pair(table: &[u8; 16], byte: u8) -> [u8; 2] {
    [table[(byte >> 4) as usize], table[(byte & 0x0f) as usize]]
}

#[inline]
fn encode_slice<'o, const UPPER: bool>(
    bytes: &[u8],
    out: &'o mut [u8],
) -> Result<&'o str, HexError> {
    let needed = bytes.len().saturating_mul(2);
    let available = out.len();
    let Some(window) = out.get_mut(..needed) else {
        return Err(HexError::OutputTooShort { needed, available });
    };
    Ok(kernel::encode_text::<UPPER>(bytes, window))
}
