// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Which plain texts a reader resolves to another type than a string.
//!
//! The forms are those of the core schema (10.3.2) and of the type pages of YAML 1.1 for
//! bool, float, int, merge, null, timestamp and value, as readers in use apply them. Those
//! take more than the pages: a `_` anywhere after the start or the sign of a number, a
//! prefix in upper case, an exponent alone such as `e1`, and a date or a time with parts of
//! one digit. They also take less: the float page admits `1.2.3`, and readers see text.

/// Words with a type. Each stands for its lower-case form, its capitalized form and its
/// upper-case form.
const WORDS: [&[u8]; 9] = [
    b"y", b"n", b"no", b"on", b"yes", b"off", b"null", b"true", b"false",
];

/// Whether a reader could resolve the plain text to another type than a string.
pub(crate) fn resolves(text: &[u8]) -> bool {
    let (signed, unsigned) = match text {
        [b'+' | b'-', rest @ ..] => (true, rest),
        _ => (false, text),
    };
    match unsigned {
        [b'0'..=b'9' | b'e' | b'E', ..] => is_number(unsigned) || (!signed && is_date(unsigned)),
        [b'_', ..] if signed => is_number(unsigned),
        b".inf" | b".Inf" | b".INF" => true,
        b".nan" | b".NaN" | b".NAN" | b"~" | b"<<" | b"=" => !signed,
        [b'.', ..] => is_number(unsigned),
        _ => !signed && is_word(unsigned),
    }
}

fn is_word(text: &[u8]) -> bool {
    if text.len() > 5 || !WORDS.iter().any(|word| text.eq_ignore_ascii_case(word)) {
        return false;
    }
    let upper = !text.iter().any(u8::is_ascii_lowercase);
    upper || !text.iter().skip(1).any(u8::is_ascii_uppercase)
}

/// A number without its sign: with a prefix for its base, in decimal form with an optional
/// exponent, or in base 60. An exponent may stand without a number before it.
fn is_number(text: &[u8]) -> bool {
    if let Some((base, digits)) = prefixed(text) {
        let known = digits.iter().all(|&byte| match base {
            b'b' => matches!(byte, b'0' | b'1' | b'_'),
            b'o' => matches!(byte, b'0'..=b'7' | b'_'),
            _ => byte.is_ascii_hexdigit() || byte == b'_',
        });
        // The int page admits a `_` alone after these two prefixes.
        let page = text.starts_with(b"0b_") || text.starts_with(b"0x_");
        return known && (page || digits.iter().any(|&byte| byte != b'_'));
    }
    let mut rest = Cursor(text);
    rest.skip(is_digit);
    let whole = !rest.take(b".");
    if !whole {
        rest.skip(is_digit);
    }
    let (number, _) = text.split_at(text.len() - rest.0.len());
    let counted = number.iter().any(u8::is_ascii_digit);
    let padded = text.starts_with(b"_");
    if padded && !counted {
        return false;
    }
    match rest.0 {
        [] => counted || !whole,
        [b'e' | b'E', power @ ..] => {
            // A reader that drops each `_` of a number finds the sign behind one.
            let mut power = Cursor(power);
            power.skip(|byte| byte == b'_');
            let _sign = power.take(b"+") || power.take(b"-");
            power.0.iter().any(u8::is_ascii_digit)
                && (counted || !rest.0.contains(&b'_'))
                && power.0.iter().all(|&byte| is_digit(byte))
        }
        [b':', ..] if whole && !padded => {
            while rest.take(b":") {
                let tens = matches!(rest.0, [b'0'..=b'5', b'0'..=b'9', ..]);
                if !rest.digits(1, 1 + usize::from(tens)) {
                    return false;
                }
            }
            if rest.take(b".") {
                rest.skip(is_digit);
            }
            rest.0.is_empty()
        }
        _ => false,
    }
}

/// The letter of a base in lower case, and what follows it. A `_` may stand before it.
fn prefixed(text: &[u8]) -> Option<(u8, &[u8])> {
    let mut rest = Cursor(text);
    rest.skip(|byte| byte == b'_');
    if !rest.take(b"0") {
        return None;
    }
    rest.skip(|byte| byte == b'_');
    let (letter, digits) = rest.0.split_first()?;
    let base = letter.to_ascii_lowercase();
    matches!(base, b'b' | b'o' | b'x').then_some((base, digits))
}

const fn is_digit(byte: u8) -> bool {
    matches!(byte, b'0'..=b'9' | b'_')
}

/// A date, or a date and a time.
fn is_date(text: &[u8]) -> bool {
    let mut rest = Cursor(text);
    if !(rest.digits(4, 4) && rest.take(b"-") && rest.digits(1, 2)) {
        return false;
    }
    if !(rest.take(b"-") && rest.digits(1, 2)) {
        return false;
    }
    if rest.0.is_empty() {
        return true;
    }
    if !rest.take(b"T") && !rest.take(b"t") && !rest.skip(|byte| byte == b' ') {
        return false;
    }
    for mark in [b":", b":", b"."] {
        if !rest.digits(1, 2) {
            return false;
        }
        if !rest.take(mark) {
            // The fraction alone is optional.
            return mark == b"." && is_zone(rest);
        }
        if mark == b"." {
            rest.skip(|byte| byte.is_ascii_digit());
        }
    }
    is_zone(rest)
}

/// The end of a time: nothing, `Z` or an offset.
fn is_zone(mut rest: Cursor<'_>) -> bool {
    if rest.0.is_empty() {
        return true;
    }
    rest.skip(|byte| byte == b' ');
    if rest.take(b"Z") {
        return rest.0.is_empty();
    }
    (rest.take(b"+") || rest.take(b"-"))
        && rest.digits(1, 2)
        && (!rest.take(b":") || rest.digits(2, 2))
        && rest.0.is_empty()
}

/// The bytes that are left to match.
struct Cursor<'a>(&'a [u8]);

impl Cursor<'_> {
    fn take(&mut self, token: &[u8]) -> bool {
        let rest = self.0.strip_prefix(token);
        self.0 = rest.unwrap_or(self.0);
        rest.is_some()
    }

    /// Pass the bytes of a class, and say whether there was one.
    fn skip(&mut self, admits: fn(u8) -> bool) -> bool {
        let end = self.0.iter().position(|&byte| !admits(byte));
        let (passed, rest) = self.0.split_at(end.unwrap_or(self.0.len()));
        self.0 = rest;
        !passed.is_empty()
    }

    /// Pass `least` to `most` digits.
    fn digits(&mut self, least: usize, most: usize) -> bool {
        let run = self
            .0
            .iter()
            .take(most)
            .take_while(|byte| byte.is_ascii_digit());
        let count = run.count();
        self.0 = self.0.get(count..).unwrap_or_default();
        count >= least
    }
}
