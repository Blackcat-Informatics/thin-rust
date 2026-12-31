// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Find where one lexical item ends. The reader, the checks of the writer and
//! the spelling helpers call these functions, so all three follow one set of
//! lexical rules.
//!
//! Each function takes the whole text and the offset of an item. A failure is
//! the offset of the first character that no valid document can have after the
//! characters before it, or the length of the text when it ends too early.

use crate::work::count;
use crate::{Form, ScalarKind};
use alloc::{borrow::Cow, string::String};
use thin_rust_byte_search::{find_byte, find_byte_in, find_byte2_or_below};
use thin_rust_time::days_in_month;

type Scan<T> = Result<T, usize>;

/// The bytes that end a bare key: every byte but `A-Z a-z 0-9 - _`.
const NOT_BARE: [bool; 256] = {
    let mut table = [true; 256];
    let mut byte = 0_u8;
    while byte < 128 {
        table[byte as usize] = !(byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_');
        byte += 1;
    }
    table
};

/// The scanned end of an item, with the decoded text if it was asked for and
/// the item is a string or a key segment.
pub(crate) struct Item<'a, T> {
    pub(crate) kind: T,
    pub(crate) end: usize,
    pub(crate) text: Option<Cow<'a, str>>,
}

/// The longest start of `input` that a TOML document can have as far as single
/// characters decide. It ends before the first sequence that is not UTF-8 and
/// before the first U+007F, which no part of the grammar admits.
pub(crate) fn admissible(input: &[u8]) -> &str {
    count(2 * input.len());
    let text = core::str::from_utf8(input).unwrap_or_else(|_| {
        // The first chunk holds the longest start that is UTF-8.
        count(input.len());
        input.utf8_chunks().next().map_or("", |first| first.valid())
    });
    // One test of every byte, with no early end, is faster than a search that stops at
    // the first U+007F on the measured inputs. The search runs only when a U+007F is
    // present, to find where the admissible start ends.
    let found = text
        .bytes()
        .fold(0, |found, byte| found | u8::from(byte == 0x7f));
    if found == 0 {
        text
    } else {
        count(text.len());
        find_byte(text.as_bytes(), 0x7f).map_or(text, |end| slice(text, 0, end))
    }
}

#[expect(
    clippy::string_slice,
    reason = "each bound is the end of the text or stands beside an ASCII byte"
)]
pub(crate) fn slice(text: &str, start: usize, end: usize) -> &str {
    &text[start..end]
}

/// The offset of the first byte from `at` that is `first`, `second` or below
/// U+0020, or the end.
pub(crate) fn plain(bytes: &[u8], at: usize, first: u8, second: u8) -> usize {
    let rest = &bytes[at..];
    count(1);
    if rest
        .first()
        .is_none_or(|&byte| byte == first || byte == second || byte < 0x20)
    {
        return at;
    }
    let length = find_byte2_or_below(rest, first, second, 0x20).unwrap_or(rest.len());
    // The search reads whole blocks of 32 bytes, and the last block twice.
    count(length + 64);
    at + length
}

/// The end of the comment at `at`.
pub(crate) fn comment(text: &str, at: usize) -> usize {
    let bytes = text.as_bytes();
    let mut end = at + 1;
    loop {
        end = plain(bytes, end, b'\n', b'\n');
        if bytes.get(end) != Some(&b'\t') {
            return end;
        }
        end += 1;
    }
}

/// The end of the run of bare key characters at `at`.
pub(crate) fn bare_key_end(bytes: &[u8], at: usize) -> usize {
    let rest = &bytes[at..];
    let length = find_byte_in(rest, &NOT_BARE).unwrap_or(rest.len());
    count(length + 1);
    at + length
}

/// Pass a newline at `at`, if there is one. A carriage return needs its line
/// feed.
pub(crate) fn newline(bytes: &[u8], at: usize) -> Scan<usize> {
    match bytes.get(at) {
        Some(b'\n') => Ok(at + 1),
        Some(b'\r') if bytes.get(at + 1) == Some(&b'\n') => Ok(at + 2),
        Some(b'\r') => Err(at + 1),
        _ => Ok(at),
    }
}

/// One segment of a key, with its decoded name.
pub(crate) fn segment(text: &str, at: usize) -> Scan<Item<'_, Form>> {
    let bytes = text.as_bytes();
    let kind = match bytes.get(at) {
        Some(b'"') => Form::Basic,
        Some(b'\'') => Form::Literal,
        _ => Form::Bare,
    };
    if kind != Form::Bare {
        let (end, text) = delimited(text, at, false, true)?;
        return Ok(Item { kind, end, text });
    }
    let end = bare_key_end(bytes, at);
    if end == at {
        return Err(at);
    }
    let text = Some(Cow::Borrowed(slice(text, at, end)));
    Ok(Item { kind, end, text })
}

/// One scalar. The text of a string is decoded if `keep` is set.
pub(crate) fn scalar(text: &str, at: usize, keep: bool) -> Scan<Item<'_, ScalarKind>> {
    let bytes = text.as_bytes();
    let Some(&quote @ (b'"' | b'\'')) = bytes.get(at) else {
        let (kind, end) = unquoted(bytes, at)?;
        count(end - at);
        return Ok(Item {
            kind,
            end,
            text: None,
        });
    };
    let (end, decoded) = delimited(text, at, true, keep)?;
    let kind = match (quote, is_multi_line(bytes, at)) {
        (b'"', false) => ScalarKind::BasicString,
        (b'"', true) => ScalarKind::MultiLineBasicString,
        (_, false) => ScalarKind::LiteralString,
        (_, true) => ScalarKind::MultiLineLiteralString,
    };
    Ok(Item {
        kind,
        end,
        text: decoded,
    })
}

/// Whether three equal quotes open the string at `at`.
fn is_multi_line(bytes: &[u8], at: usize) -> bool {
    bytes[at + 1..].starts_with(&[bytes[at]; 2])
}

/// The decoded text of a string. It borrows until the first escape.
struct Decoded<'a> {
    text: &'a str,
    /// The start of the run that is not copied yet.
    from: usize,
    owned: Option<String>,
    keep: bool,
}

impl<'a> Decoded<'a> {
    /// Replace the source from `at` to `next` by `character`, or by nothing.
    fn escape(&mut self, at: usize, next: usize, character: Option<char>) {
        if self.keep {
            count(next - self.from);
            let owned = self.owned.get_or_insert_default();
            owned.push_str(slice(self.text, self.from, at));
            owned.extend(character);
        }
        self.from = next;
    }

    fn finish(self, end: usize) -> Option<Cow<'a, str>> {
        if !self.keep {
            return None;
        }
        count(end - self.from);
        let rest = slice(self.text, self.from, end);
        Some(match self.owned {
            None => Cow::Borrowed(rest),
            Some(mut owned) => {
                owned.push_str(rest);
                Cow::Owned(owned)
            }
        })
    }
}

/// A string in quotes of either sort. Three quotes open a string of several
/// lines only if `lines` is set.
fn delimited(
    text: &str,
    start: usize,
    lines: bool,
    keep: bool,
) -> Scan<(usize, Option<Cow<'_, str>>)> {
    let bytes = text.as_bytes();
    let quote = bytes[start];
    let basic = quote == b'"';
    let multi = lines && is_multi_line(bytes, start);
    let mut at = if multi {
        newline(bytes, start + 3)?
    } else {
        start + 1
    };
    let mut decoded = Decoded {
        text,
        from: at,
        owned: None,
        keep,
    };
    let stop = if basic { b'\\' } else { quote };
    loop {
        at = plain(bytes, at, quote, stop);
        match bytes.get(at) {
            Some(b'\t') => at += 1,
            Some(&byte) if byte == quote && !multi => {
                return Ok((at + 1, decoded.finish(at)));
            }
            Some(&byte) if byte == quote => {
                // Two quotes can stand before the three that close the string.
                let run = bytes[at..]
                    .iter()
                    .take(5)
                    .take_while(|&&next| next == quote)
                    .count();
                count(run);
                at += run;
                if run >= 3 {
                    return Ok((at, decoded.finish(at - 3)));
                }
            }
            Some(b'\\') if basic => {
                let (next, character) = escape(bytes, at, multi)?;
                decoded.escape(at, next, character);
                at = next;
            }
            Some(b'\n' | b'\r') if multi => at = newline(bytes, at)?,
            _ => return Err(at),
        }
    }
}

/// The end of the escape at `at` and its character. An escaped newline has
/// none.
fn escape(bytes: &[u8], at: usize, multi: bool) -> Scan<(usize, Option<char>)> {
    let next = at + 1;
    let character = match bytes.get(next) {
        Some(b'"') => '"',
        Some(b'\\') => '\\',
        Some(b'b') => '\u{8}',
        Some(b'e') => '\u{1b}',
        Some(b'f') => '\u{c}',
        Some(b'n') => '\n',
        Some(b'r') => '\r',
        Some(b't') => '\t',
        Some(b'x') => return hexadecimal(bytes, next + 1, 2),
        Some(b'u') => return hexadecimal(bytes, next + 1, 4),
        Some(b'U') => return hexadecimal(bytes, next + 1, 8),
        Some(b' ' | b'\t' | b'\n' | b'\r') if multi => {
            return Ok((escaped_newline(bytes, next)?, None));
        }
        _ => return Err(next),
    };
    Ok((next + 1, Some(character)))
}

/// The end of blank space from `at` that must hold a newline.
fn escaped_newline(bytes: &[u8], at: usize) -> Scan<usize> {
    let first = blank_end(bytes, at);
    let mut end = newline(bytes, first)?;
    if end == first {
        return Err(end);
    }
    loop {
        let next = newline(bytes, blank_end(bytes, end))?;
        if next == end {
            return Ok(end);
        }
        end = next;
    }
}

/// The end of the spaces and tabs from `at`.
pub(crate) fn blank_end(bytes: &[u8], at: usize) -> usize {
    let length = bytes[at..]
        .iter()
        .take_while(|&&byte| byte == b' ' || byte == b'\t')
        .count();
    count(length + 1);
    at + length
}

/// The character of `length` hexadecimal digits. A digit fails when no scalar
/// value starts with the digits up to it.
fn hexadecimal(bytes: &[u8], start: usize, length: usize) -> Scan<(usize, Option<char>)> {
    let end = start + length;
    count(length);
    let mut value = 0_u32;
    for at in start..end {
        let digit = bytes
            .get(at)
            .and_then(|&byte| char::from(byte).to_digit(16))
            .ok_or(at)?;
        value = value << 4 | digit;
        let open_bits = 4 * (end - at - 1);
        let least = value << open_bits;
        let most = least | ((1 << open_bits) - 1);
        if least > 0x0010_ffff || (least >= 0xd800 && most <= 0xdfff) {
            return Err(at);
        }
    }
    let character = char::from_u32(value).ok_or(end - 1)?;
    Ok((end, Some(character)))
}

/// A scalar that is not a string.
fn unquoted(bytes: &[u8], at: usize) -> Scan<(ScalarKind, usize)> {
    let word = |word, kind| Ok((kind, keyword(bytes, at, word)?));
    match bytes.get(at) {
        Some(b't') => word(b"true", ScalarKind::Boolean),
        Some(b'f') => word(b"false", ScalarKind::Boolean),
        Some(b'i') => word(b"inf", ScalarKind::Float),
        Some(b'n') => word(b"nan", ScalarKind::Float),
        Some(b'0'..=b'9') => unsigned(bytes, at),
        Some(b'+' | b'-') => match bytes.get(at + 1) {
            Some(b'i') => Ok((ScalarKind::Float, keyword(bytes, at + 1, b"inf")?)),
            Some(b'n') => Ok((ScalarKind::Float, keyword(bytes, at + 1, b"nan")?)),
            Some(b'0') => fraction(bytes, at + 2),
            Some(b'1'..=b'9') => fraction(bytes, digits(bytes, at + 1, 10)?),
            _ => Err(at + 1),
        },
        _ => Err(at),
    }
}

fn keyword(bytes: &[u8], at: usize, word: &[u8]) -> Scan<usize> {
    for (index, byte) in word.iter().enumerate() {
        if bytes.get(at + index) != Some(byte) {
            return Err(at + index);
        }
    }
    Ok(at + word.len())
}

/// Digits of a base, with single underscores between them.
fn digits(bytes: &[u8], mut at: usize, radix: u32) -> Scan<usize> {
    let is_digit = |at: usize| {
        bytes
            .get(at)
            .is_some_and(|&byte| char::from(byte).is_digit(radix))
    };
    loop {
        if !is_digit(at) {
            return Err(at);
        }
        while is_digit(at) {
            at += 1;
        }
        if bytes.get(at) != Some(&b'_') {
            return Ok(at);
        }
        at += 1;
    }
}

/// A scalar that starts with a digit: a number, a date or a time.
fn unsigned(bytes: &[u8], at: usize) -> Scan<(ScalarKind, usize)> {
    let plain = bytes[at..]
        .iter()
        .take(4)
        .take_while(|byte| byte.is_ascii_digit())
        .count();
    let after = bytes.get(at + plain);
    match (plain, after) {
        (2, Some(b':')) if &bytes[at..at + 2] <= b"23".as_slice() => {
            return Ok((ScalarKind::LocalTime, time(bytes, at)?));
        }
        (4, Some(b'-')) => return date(bytes, at),
        _ => {}
    }
    if bytes[at] != b'0' {
        return fraction(bytes, digits(bytes, at, 10)?);
    }
    if plain > 1 {
        // A leading zero is the start of a time or a date and of no number.
        return Err(at + plain);
    }
    let radix = match after {
        Some(b'x') => 16,
        Some(b'o') => 8,
        Some(b'b') => 2,
        _ => return fraction(bytes, at + 1),
    };
    Ok((ScalarKind::Integer, digits(bytes, at + 2, radix)?))
}

/// The rest of a decimal number after its integer part.
fn fraction(bytes: &[u8], mut end: usize) -> Scan<(ScalarKind, usize)> {
    let mut kind = ScalarKind::Integer;
    if bytes.get(end) == Some(&b'.') {
        kind = ScalarKind::Float;
        end = digits(bytes, end + 1, 10)?;
    }
    if let Some(b'e' | b'E') = bytes.get(end) {
        kind = ScalarKind::Float;
        let signed = matches!(bytes.get(end + 1), Some(b'+' | b'-'));
        end = digits(bytes, end + 1 + usize::from(signed), 10)?;
    }
    Ok((kind, end))
}

/// Pass one byte that must stand at `at`.
fn expect(bytes: &[u8], at: usize, byte: u8) -> Scan<usize> {
    if bytes.get(at) == Some(&byte) {
        Ok(at + 1)
    } else {
        Err(at)
    }
}

/// A field of two digits from `least` to `most`. A digit fails when no value in
/// the bounds has it there.
fn field(bytes: &[u8], at: usize, least: u8, most: u8) -> Scan<(u8, usize)> {
    let digit = |at: usize| match bytes.get(at) {
        Some(byte @ b'0'..=b'9') => Ok(byte - b'0'),
        _ => Err(at),
    };
    let tens = digit(at)? * 10;
    if tens > most || tens + 9 < least {
        return Err(at);
    }
    let value = tens + digit(at + 1)?;
    if value < least || value > most {
        return Err(at + 1);
    }
    Ok((value, at + 2))
}

/// The end of an hour and a minute.
fn hour_minute(bytes: &[u8], at: usize) -> Scan<usize> {
    let (_, end) = field(bytes, at, 0, 23)?;
    let (_, end) = field(bytes, expect(bytes, end, b':')?, 0, 59)?;
    Ok(end)
}

/// The end of a time of day without an offset.
fn time(bytes: &[u8], at: usize) -> Scan<usize> {
    let end = hour_minute(bytes, at)?;
    if bytes.get(end) != Some(&b':') {
        return Ok(end);
    }
    let (_, end) = field(bytes, end + 1, 0, 60)?;
    if bytes.get(end) != Some(&b'.') {
        return Ok(end);
    }
    let length = bytes[end + 1..]
        .iter()
        .take_while(|byte| byte.is_ascii_digit())
        .count();
    if length == 0 {
        return Err(end + 1);
    }
    Ok(end + 1 + length)
}

/// A date, with a time and an offset if they follow. The four digits of the
/// year and the hyphen after them are known.
fn date(bytes: &[u8], at: usize) -> Scan<(ScalarKind, usize)> {
    let year = bytes[at..at + 4]
        .iter()
        .fold(0, |year, byte| year * 10 + u16::from(byte - b'0'));
    let (month, end) = field(bytes, at + 5, 1, 12)?;
    let (_, end) = field(
        bytes,
        expect(bytes, end, b'-')?,
        1,
        days_in_month(year, month),
    )?;
    let timed = match bytes.get(end) {
        Some(b'T' | b't') => true,
        // A space belongs to the value only if a time follows it.
        Some(b' ') => bytes.get(end + 1).is_some_and(u8::is_ascii_digit),
        _ => false,
    };
    if !timed {
        return Ok((ScalarKind::LocalDate, end));
    }
    let end = time(bytes, end + 1)?;
    match bytes.get(end) {
        Some(b'Z' | b'z') => Ok((ScalarKind::OffsetDateTime, end + 1)),
        Some(b'+' | b'-') => Ok((ScalarKind::OffsetDateTime, hour_minute(bytes, end + 1)?)),
        _ => Ok((ScalarKind::LocalDateTime, end)),
    }
}

/// Whether the value of a well-formed integer fits an `i64`.
pub(crate) fn fits_i64(source: &str) -> bool {
    let negative = source.starts_with('-');
    let magnitude = source.trim_start_matches(['+', '-']);
    let (radix, digits) = match magnitude.as_bytes() {
        [b'0', b'x', digits @ ..] => (16, digits),
        [b'0', b'o', digits @ ..] => (8, digits),
        [b'0', b'b', digits @ ..] => (2, digits),
        digits => (10, digits),
    };
    count(source.len());
    digits
        .iter()
        .filter_map(|&byte| char::from(byte).to_digit(radix))
        .try_fold(0_u64, |value, digit| {
            value.checked_mul(radix.into())?.checked_add(digit.into())
        })
        .is_some_and(|value| value <= i64::MAX.unsigned_abs() + u64::from(negative))
}
