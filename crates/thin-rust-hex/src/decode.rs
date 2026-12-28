// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Reading digits as bytes.

#[cfg(feature = "std")]
use std::vec::Vec;

use crate::HexError;

/// Digits classified per step of a decode: one 128-bit vector of bytes.
const LANES: usize = 16;

/// Classifies and values `N` digits by comparisons and masks only: each
/// lane's nibble into `values`, and a non-digit's `0xFF` OR-ed into its lane
/// of `rejected` (`0x00` for a digit). `ANY_CASE` accepts `A`–`F` as well as
/// `a`–`f`. The one digit classification every reader runs: sixteen lanes in
/// the decoders, where the loop packs into byte compares, one in [`nibble`].
///
/// Always inlined: a sixteen-lane instance left out of line is four calls per
/// 64-digit read with its lanes spilled through memory between them.
#[expect(
    clippy::inline_always,
    reason = "the byte-compare lanes must be in the decoder that runs them; an out-of-line \
              instance spills every lane through memory"
)]
#[inline(always)]
fn classify<const ANY_CASE: bool, const N: usize>(
    digits: &[u8; N],
    values: &mut [u8; N],
    rejected: &mut [u8; N],
) {
    for ((value, reject), &b) in values.iter_mut().zip(rejected.iter_mut()).zip(digits) {
        let decimal = b.wrapping_sub(b'0');
        let letter = (if ANY_CASE { b | 0x20 } else { b }).wrapping_sub(b'a');
        let is_decimal = u8::from(decimal < 10).wrapping_neg();
        let is_letter = u8::from(letter < 6).wrapping_neg();
        *value = (decimal & is_decimal) | (letter.wrapping_add(10) & is_letter);
        *reject |= !(is_decimal | is_letter);
    }
}

/// One digit through [`classify`].
#[inline]
fn digit_value<const ANY_CASE: bool>(byte: u8) -> Option<u8> {
    let (mut value, mut rejected) = ([0u8], [0u8]);
    classify::<ANY_CASE, 1>(&[byte], &mut value, &mut rejected);
    (rejected[0] == 0).then_some(value[0])
}

/// The value of one hex digit of either case, or `None` for any other byte.
///
/// Strict: a digit is one of `0`–`9`, `a`–`f`, `A`–`F` and nothing else (no
/// sign, no whitespace, no non-ASCII byte). The digit reader of every grammar
/// that spells a code point or a byte in hex (`\uXXXX`, `%XX`, `&#xX;`).
/// Allocates nothing and does not panic.
///
/// ```
/// use thin_rust_hex::nibble;
///
/// assert_eq!(nibble(b'7'), Some(7));
/// assert_eq!(nibble(b'b'), Some(11));
/// assert_eq!(nibble(b'B'), Some(11));
/// assert_eq!(nibble(b'g'), None);
/// assert_eq!(nibble(b'+'), None);
/// ```
#[must_use]
#[inline]
pub fn nibble(byte: u8) -> Option<u8> {
    digit_value::<true>(byte)
}

/// The number one or more hex digits of either case spell, most significant
/// first, or `None` when `digits` is empty, holds a byte that is not a digit,
/// or spells a value above [`u32::MAX`].
///
/// Strict like [`nibble`], which reads each digit: no sign, no `0x` prefix, no
/// whitespace, where `u32::from_str_radix` accepts a leading `+`. Leading
/// zeros are value-neutral and any number of them is accepted, as the grammars
/// that spell a code point in variable-length hex allow (`&#x0041;`,
/// ECMAScript's `\u{0041}`, a Unicode Character Database field). Allocates
/// nothing and does not panic.
///
/// ```
/// use thin_rust_hex::parse_u32;
///
/// assert_eq!(parse_u32(b"1F431"), Some(0x1_F431));
/// assert_eq!(parse_u32(b"000000000041"), Some(0x41));
/// assert_eq!(parse_u32(b"FFFFFFFF"), Some(u32::MAX));
/// assert_eq!(parse_u32(b"100000000"), None);
/// assert_eq!(parse_u32(b"+41"), None);
/// assert_eq!(parse_u32(b""), None);
/// ```
#[must_use]
pub fn parse_u32(digits: &[u8]) -> Option<u32> {
    if digits.is_empty() {
        return None;
    }
    digits.iter().try_fold(0_u32, |value, &byte| {
        let digit = nibble(byte)?;
        value.checked_mul(16)?.checked_add(u32::from(digit))
    })
}

/// The value of one canonical lowercase hex digit (`0`–`9`, `a`–`f`), or
/// `None` for any other byte, uppercase `A`–`F` included: the digit reader of
/// a form whose every value has exactly one spelling. Allocates nothing and
/// does not panic.
///
/// ```
/// use thin_rust_hex::nibble_canonical;
///
/// assert_eq!(nibble_canonical(b'b'), Some(11));
/// assert_eq!(nibble_canonical(b'B'), None);
/// ```
#[must_use]
#[inline]
pub fn nibble_canonical(byte: u8) -> Option<u8> {
    digit_value::<false>(byte)
}

/// Whether no lane of the rejection accumulator is set.
#[inline]
fn clean(rejected: &[u8; LANES]) -> bool {
    rejected.iter().fold(0, |any, &lane| any | lane) == 0
}

/// Check length first, then return the first invalid digit by byte offset.
#[inline]
fn validate<const ANY_CASE: bool>(digits: &[u8]) -> Result<(), HexError> {
    if !digits.len().is_multiple_of(2) {
        return Err(HexError::OddLength { len: digits.len() });
    }
    validate_digits::<ANY_CASE>(digits)
}

#[inline]
fn validate_digits<const ANY_CASE: bool>(digits: &[u8]) -> Result<(), HexError> {
    let (chunks, tail) = digits.as_chunks::<LANES>();
    for (index, chunk) in chunks.iter().enumerate() {
        let mut rejected = [0; LANES];
        classify::<ANY_CASE, LANES>(chunk, &mut [0; LANES], &mut rejected);
        if !clean(&rejected) {
            return Err(bad_digit(index, chunk, &rejected));
        }
    }
    for (index, &byte) in tail.iter().enumerate() {
        if digit_value::<ANY_CASE>(byte).is_none() {
            return Err(HexError::InvalidDigit {
                offset: digits.len() - tail.len() + index,
                byte,
            });
        }
    }

    Ok(())
}

#[inline]
fn pack(pair: [u8; 2]) -> u8 {
    // ASCII digits carry their value in the low nibble. Letters in
    // either case have bit 6 set and low nibbles 1..=6, so add nine. Both
    // digits of a pair are valued in one 16-bit lane, the high digit in the
    // low byte, because SSE2 multiplies 16-bit lanes and not bytes.
    let pair = u16::from_le_bytes(pair);
    let values = (pair & 0x0f0f) + ((pair >> 6) & 0x0101) * 9;
    let [byte, _] = ((values << 4) | (values >> 8)).to_le_bytes();
    byte
}

#[inline]
fn checked_pairs<const ANY_CASE: bool>(
    text: &str,
) -> Result<impl ExactSizeIterator<Item = u8> + '_, HexError> {
    let digits = text.as_bytes();
    validate::<ANY_CASE>(digits)?;
    Ok(digits.as_chunks::<2>().0.iter().copied().map(pack))
}

/// A strict incremental reader. Each call needs space for the complete
/// pairs it finishes. One trailing digit can span calls. No allocation.
#[derive(Clone, Debug, Default)]
pub struct HexDecoder {
    offset: usize,
    high: Option<u8>,
    canonical: bool,
}

impl HexDecoder {
    /// Start a stream accepting either case.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            offset: 0,
            high: None,
            canonical: false,
        }
    }

    /// Start a stream accepting only lowercase hexadecimal digits.
    #[must_use]
    pub const fn canonical() -> Self {
        Self {
            canonical: true,
            ..Self::new()
        }
    }

    /// Decode a chunk and return the byte count written to the start of
    /// `out`. An empty chunk has no effect.
    ///
    /// # Errors
    /// Reject a total input length above `usize::MAX`, the first invalid
    /// digit at its absolute input offset, or insufficient space for this
    /// chunk, in that order. A refusal leaves both the reader and output
    /// untouched, so the caller may retry the chunk.
    pub fn feed(&mut self, digits: &[u8], out: &mut [u8]) -> Result<usize, HexError> {
        let end = self
            .offset
            .checked_add(digits.len())
            .ok_or(HexError::LengthOverflow)?;
        let check = if self.canonical {
            validate_digits::<false>(digits)
        } else {
            validate_digits::<true>(digits)
        };
        check.map_err(|error| match error {
            HexError::InvalidDigit { offset, byte } => HexError::InvalidDigit {
                offset: self.offset + offset,
                byte,
            },
            other => other,
        })?;
        let needed = end / 2 - self.offset / 2;
        if out.len() < needed {
            return Err(HexError::OutputTooShort {
                needed,
                available: out.len(),
            });
        }
        if digits.is_empty() {
            return Ok(0);
        }
        let (digits, out) = if let Some(high) = self.high {
            out[0] = pack([high, digits[0]]);
            (&digits[1..], &mut out[1..])
        } else {
            (digits, out)
        };
        let (pairs, tail) = digits.as_chunks::<2>();
        for (slot, pair) in out.iter_mut().zip(pairs) {
            *slot = pack(*pair);
        }
        self.high = tail.first().copied();
        self.offset = end;
        Ok(needed)
    }

    /// Check whether the stream ends on a complete pair.
    ///
    /// # Errors
    /// [`HexError::OddLength`] gives the total byte count if one digit
    /// still needs its partner. The caller may supply more digits.
    pub const fn finish(&self) -> Result<(), HexError> {
        if self.high.is_some() {
            return Err(HexError::OddLength { len: self.offset });
        }
        Ok(())
    }
}

/// Validate all digits of either case and borrow them as decoded bytes.
/// Use the iterator's length to reserve storage before reading. No allocation.
///
/// # Errors
/// Returns [`HexError::OddLength`] before [`HexError::InvalidDigit`].
/// The latter identifies the first invalid byte.
pub fn decoded_bytes(text: &str) -> Result<impl ExactSizeIterator<Item = u8> + '_, HexError> {
    checked_pairs::<true>(text)
}

/// Validate lowercase digits and borrow them as in [`decoded_bytes`].
///
/// # Errors
/// As in [`decoded_bytes`], with uppercase letters also invalid.
pub fn decoded_bytes_canonical(
    text: &str,
) -> Result<impl ExactSizeIterator<Item = u8> + '_, HexError> {
    checked_pairs::<false>(text)
}

fn compact<const ANY_CASE: bool>(digits: &mut [u8]) -> Result<&[u8], HexError> {
    validate::<ANY_CASE>(digits)?;
    let len = digits.len() / 2;
    // The write index never advances past the pair just read.
    for i in 0..len {
        digits[i] = pack([digits[2 * i], digits[2 * i + 1]]);
    }
    Ok(&digits[..len])
}

/// Replace the first half of `digits` with the decoded bytes of either
/// case and return that prefix. The second half stays intact. No allocation.
///
/// # Errors
/// Returns [`HexError::OddLength`] before [`HexError::InvalidDigit`], which
/// identifies the first invalid byte. Either error leaves every byte intact.
pub fn decode_in_place(digits: &mut [u8]) -> Result<&[u8], HexError> {
    compact::<true>(digits)
}

/// Decode lowercase digits in place as in [`decode_in_place`].
///
/// # Errors
/// As in [`decode_in_place`], with uppercase letters also invalid.
/// On refusal the entire input stays intact.
pub fn decode_canonical_in_place(digits: &mut [u8]) -> Result<&[u8], HexError> {
    compact::<false>(digits)
}

/// Locate the first rejected digit only on failure, leaving the success
/// path with a single vector reduction per block.
#[cold]
fn bad_digit(index: usize, chunk: &[u8; LANES], rejected: &[u8; LANES]) -> HexError {
    // Each bad lane is 0xff. Little-endian order puts the first such lane
    // at the least significant set bit.
    let lane = u128::from_le_bytes(*rejected).trailing_zeros() as usize / 8;
    HexError::InvalidDigit {
        offset: index * LANES + lane,
        byte: chunk[lane],
    }
}

/// Checks `text` as [`decode_to_slice`] does and returns the number of bytes
/// it decodes to, for a caller that sizes its buffer first.
///
/// Reads the whole text. Allocates nothing and does not panic.
///
/// # Errors
///
/// The lexical errors of [`decode_to_slice`].
///
/// ```
/// use thin_rust_hex::{HexError, decoded_len};
///
/// assert_eq!(decoded_len("00fF"), Ok(2));
/// assert_eq!(decoded_len("00f"), Err(HexError::OddLength { len: 3 }));
/// ```
pub fn decoded_len(text: &str) -> Result<usize, HexError> {
    Ok(decoded_bytes(text)?.len())
}

/// Reads base16 text of either case into the start of `output` and returns
/// the number of bytes written. The lexical space is that of `xsd:hexBinary`,
/// `([0-9a-fA-F]{2})*`. The empty text is the empty byte string.
///
/// Any bytes of `output` after the result stay as they are. Allocates nothing
/// and does not panic.
///
/// # Errors
///
/// [`HexError::OddLength`] for an odd number of bytes, then
/// [`HexError::InvalidDigit`] naming the first byte that is not a digit, then
/// [`HexError::OutputTooShort`] when valid text needs more room than `output`
/// has. Each leaves `output` unchanged.
///
/// ```
/// use thin_rust_hex::{HexError, decode_to_slice};
///
/// let mut bytes = [0; 2];
/// assert_eq!(decode_to_slice("00fF", &mut bytes), Ok(2));
/// assert_eq!(bytes, [0x00, 0xff]);
/// assert_eq!(
///     decode_to_slice("00fF", &mut bytes[..1]),
///     Err(HexError::OutputTooShort { needed: 2, available: 1 })
/// );
/// ```
pub fn decode_to_slice(text: &str, output: &mut [u8]) -> Result<usize, HexError> {
    read_to_slice::<true>(text, output)
}

/// Reads canonical lowercase base16 text into the start of `output`:
/// [`decode_to_slice`] refusing `A`–`F` as it refuses any other non-digit, at
/// the same cost.
///
/// # Errors
///
/// Those of [`decode_to_slice`], in the same order. Each leaves `output`
/// unchanged.
///
/// ```
/// use thin_rust_hex::{HexError, decode_canonical_to_slice};
///
/// let mut bytes = [0; 2];
/// assert_eq!(decode_canonical_to_slice("00ff", &mut bytes), Ok(2));
/// assert_eq!(
///     decode_canonical_to_slice("00fF", &mut bytes),
///     Err(HexError::InvalidDigit { offset: 3, byte: b'F' })
/// );
/// ```
pub fn decode_canonical_to_slice(text: &str, output: &mut [u8]) -> Result<usize, HexError> {
    read_to_slice::<false>(text, output)
}

fn read_to_slice<const ANY_CASE: bool>(text: &str, output: &mut [u8]) -> Result<usize, HexError> {
    let bytes = checked_pairs::<ANY_CASE>(text)?;
    let needed = bytes.len();
    if output.len() < needed {
        return Err(HexError::OutputTooShort {
            needed,
            available: output.len(),
        });
    }
    for (slot, byte) in output.iter_mut().zip(bytes) {
        *slot = byte;
    }
    Ok(needed)
}

/// Reads base16 text of either case into bytes: the `xsd:hexBinary` lexical
/// space, `([0-9a-fA-F]{2})*`. The empty text is the empty byte string.
///
/// Makes one allocation, of the exact length. A refused text and the empty one
/// allocate nothing. Needs the `std` feature.
///
/// # Errors
///
/// [`HexError::OddLength`] for an odd number of bytes, and otherwise
/// [`HexError::InvalidDigit`] naming the first byte that is not a digit.
///
/// ```
/// use thin_rust_hex::{HexError, decode};
///
/// assert_eq!(decode("00fF"), Ok(vec![0x00, 0xff]));
/// assert_eq!(decode(""), Ok(vec![]));
/// assert_eq!(decode("abc"), Err(HexError::OddLength { len: 3 }));
/// assert_eq!(decode("0g"), Err(HexError::InvalidDigit { offset: 1, byte: b'g' }));
/// ```
#[cfg(feature = "std")]
pub fn decode(text: &str) -> Result<Vec<u8>, HexError> {
    Ok(decoded_bytes(text)?.collect())
}

/// Reads canonical lowercase base16 text into bytes: [`decode`] refusing
/// `A`–`F` as it refuses any other non-digit, at the same cost. Needs the
/// `std` feature.
///
/// # Errors
///
/// [`HexError::OddLength`] for an odd number of bytes, and otherwise
/// [`HexError::InvalidDigit`] naming the first byte that is not a lowercase
/// digit.
///
/// ```
/// use thin_rust_hex::{HexError, decode_canonical};
///
/// assert_eq!(decode_canonical("00ff"), Ok(vec![0x00, 0xff]));
/// assert_eq!(decode_canonical("00fF"), Err(HexError::InvalidDigit { offset: 3, byte: b'F' }));
/// ```
#[cfg(feature = "std")]
pub fn decode_canonical(text: &str) -> Result<Vec<u8>, HexError> {
    Ok(decoded_bytes_canonical(text)?.collect())
}

/// The 64-digit reader: every chunk classified first, the accumulator folded
/// once, and only a clean input packed — no data-dependent branch inside
/// either fixed-length pass.
#[inline]
fn decode_fixed<const ANY_CASE: bool>(text: &str) -> Option<[u8; 32]> {
    let digits: &[u8; 64] = text.as_bytes().try_into().ok()?;
    let (chunks, _) = digits.as_chunks::<LANES>();
    let mut nibbles = [[0_u8; LANES]; 64 / LANES];
    let mut rejected = [0_u8; LANES];
    for (values, chunk) in nibbles.iter_mut().zip(chunks) {
        classify::<ANY_CASE, LANES>(chunk, values, &mut rejected);
    }
    if !clean(&rejected) {
        return None;
    }
    let mut out = [0_u8; 32];
    let pairs = nibbles.as_flattened().as_chunks::<2>().0;
    for (byte, pair) in out.iter_mut().zip(pairs) {
        *byte = (pair[0] << 4) | pair[1];
    }
    Some(out)
}

/// Reads exactly 64 digits of either case into 32 bytes, or `None` for any
/// other length or any non-digit. A caller that needs to know what is wrong
/// calls [`decode_to_slice`]. Allocates nothing and does not panic.
///
/// ```
/// let text = "00".repeat(31) + "fF";
/// assert_eq!(thin_rust_hex::decode_32(&text).map(|d| d[31]), Some(0xff));
/// assert_eq!(thin_rust_hex::decode_32("ff"), None);
/// ```
#[must_use]
pub fn decode_32(text: &str) -> Option<[u8; 32]> {
    decode_fixed::<true>(text)
}

/// Reads exactly 64 canonical lowercase digits into 32 bytes, or `None` for
/// any other length, any uppercase digit, or any other non-digit: the reader
/// of a content address, whose every value has exactly one spelling. Allocates
/// nothing and does not panic.
///
/// ```
/// let text = "00".repeat(31) + "ff";
/// assert_eq!(thin_rust_hex::decode_32_canonical(&text).map(|d| d[31]), Some(0xff));
/// assert_eq!(thin_rust_hex::decode_32_canonical(&text.to_uppercase()), None);
/// ```
#[must_use]
pub fn decode_32_canonical(text: &str) -> Option<[u8; 32]> {
    decode_fixed::<false>(text)
}
