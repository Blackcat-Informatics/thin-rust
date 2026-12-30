// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Reading and writing pointers and reference tokens.

use crate::PointerError;

/// Checks a whole pointer: a nonempty pointer begins with `/`, and every `~`
/// is followed by `0` or `1`.
///
/// # Errors
///
/// [`PointerError::MissingSlash`] for a nonempty pointer that does not begin
/// with `/`, and [`PointerError::InvalidEscape`] for a `~` that is not
/// followed by `0` or `1`, or that ends the pointer.
pub fn validate(pointer: &str) -> Result<(), PointerError> {
    let bytes = pointer.as_bytes();
    if bytes.first().is_some_and(|&first| first != b'/') {
        return Err(PointerError::MissingSlash { offset: 0 });
    }
    check_escapes(bytes)
}

/// The `~` checks of [`validate`] for a token or a pointer.
fn check_escapes(bytes: &[u8]) -> Result<(), PointerError> {
    for (offset, &byte) in bytes.iter().enumerate() {
        if byte == b'~' {
            match bytes.get(offset + 1) {
                Some(b'0' | b'1') => {}
                Some(&next) => return Err(PointerError::InvalidEscape { offset, byte: next }),
                None => return Err(PointerError::InvalidEscape { offset, byte: 0 }),
            }
        }
    }
    Ok(())
}

/// The reference tokens of a pointer, as their raw text: still escaped, and
/// without the `/` that precedes each of them.
///
/// The empty pointer has no tokens. The pointer `/` has one token, which is
/// empty. Pass each token to [`decode_token_to_slice`] to read its name.
///
/// ```
/// use thin_rust_json_pointer::Tokens;
///
/// let raw: Vec<&str> = Tokens::new("/foo//0").unwrap().collect();
/// assert_eq!(raw, ["foo", "", "0"]);
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tokens<'a> {
    rest: Option<&'a str>,
}

impl<'a> Tokens<'a> {
    /// Validates `pointer` and begins its tokens.
    ///
    /// # Errors
    ///
    /// Every refusal of [`validate`].
    pub fn new(pointer: &'a str) -> Result<Self, PointerError> {
        validate(pointer)?;
        Ok(Self {
            rest: pointer.strip_prefix('/'),
        })
    }
}

impl<'a> Iterator for Tokens<'a> {
    type Item = &'a str;

    fn next(&mut self) -> Option<&'a str> {
        let rest = self.rest?;
        if let Some((token, after)) = rest.split_once('/') {
            self.rest = Some(after);
            Some(token)
        } else {
            self.rest = None;
            Some(rest)
        }
    }
}

/// The number of bytes that `name` takes as a reference token: `~` and `/`
/// take two each and every other byte takes one.
///
/// # Errors
///
/// [`PointerError::LengthOverflow`] when the length does not fit in `usize`.
pub fn encoded_token_len(name: &str) -> Result<usize, PointerError> {
    name.bytes().try_fold(0_usize, |len, byte| {
        let width = if matches!(byte, b'~' | b'/') { 2 } else { 1 };
        len.checked_add(width).ok_or(PointerError::LengthOverflow)
    })
}

/// Writes `name` as a reference token to the front of `output`, with `~` as
/// `~0` and `/` as `~1`, and returns the number of bytes written. Nothing
/// precedes the token; the caller writes the `/` of its pointer.
///
/// # Errors
///
/// [`PointerError::OutputTooShort`] when `output` cannot hold the token and
/// [`PointerError::LengthOverflow`] when its length does not fit. Nothing is
/// written in either case.
pub fn encode_token_to_slice(name: &str, output: &mut [u8]) -> Result<usize, PointerError> {
    let needed = encoded_token_len(name)?;
    let available = output.len();
    let output = output
        .get_mut(..needed)
        .ok_or(PointerError::OutputTooShort { needed, available })?;
    let mut at = 0;
    for byte in name.bytes() {
        let escape: &[u8] = match byte {
            b'~' => b"~0",
            b'/' => b"~1",
            _ => &[byte],
        };
        output[at..at + escape.len()].copy_from_slice(escape);
        at += escape.len();
    }
    Ok(needed)
}

/// Writes `name` as a reference token to `emit` in pieces, with `~` as `~0`
/// and `/` as `~1`. The pieces concatenate to the token that
/// [`encode_token_to_slice`] writes. A piece is never empty, and nothing
/// precedes the token.
///
/// The first refusal of `emit` stops the writer and is returned unchanged, so
/// the caller keeps its own error type.
///
/// # Errors
///
/// Returns the first error that `emit` returns.
pub fn encode_token_pieces<E>(
    name: &str,
    mut emit: impl FnMut(&str) -> Result<(), E>,
) -> Result<(), E> {
    let mut start = 0;
    for (at, byte) in name.bytes().enumerate() {
        let escape = match byte {
            b'~' => "~0",
            b'/' => "~1",
            _ => continue,
        };
        if at > start {
            emit(span(name, start, at))?;
        }
        emit(escape)?;
        start = at + 1;
    }
    if name.len() > start {
        emit(span(name, start, name.len()))?;
    }
    Ok(())
}

/// Writes the pointer for `names` to `emit` in pieces: each name is a `/`
/// followed by its reference token, as [`encode_token_pieces`] writes it.
/// No names write the empty pointer, which refers to the whole document.
/// The pieces concatenate to the pointer that [`encode_token_to_slice`]
/// writes for each name in turn.
///
/// The first refusal of `emit` stops the writer and is returned unchanged.
///
/// # Errors
///
/// Returns the first error that `emit` returns.
pub fn encode_pointer_pieces<'a, E>(
    names: impl IntoIterator<Item = &'a str>,
    mut emit: impl FnMut(&str) -> Result<(), E>,
) -> Result<(), E> {
    for name in names {
        emit("/")?;
        encode_token_pieces(name, &mut emit)?;
    }
    Ok(())
}

/// The text from `from` to `to`. Both ends lie on a character boundary:
/// each is zero, the end of `name`, or one past an ASCII `~` or `/`.
#[expect(
    clippy::expect_used,
    reason = "INVARIANT: the ends of a token piece lie on character boundaries"
)]
fn span(name: &str, from: usize, to: usize) -> &str {
    name.get(from..to)
        .expect("INVARIANT: the ends of a token piece lie on character boundaries")
}

/// The number of bytes that [`decode_token_to_slice`] writes for `token`.
///
/// Offsets in a refusal count from the start of `token`.
///
/// # Errors
///
/// [`PointerError::InvalidEscape`] for a `~` that is not followed by `0` or
/// `1`.
pub fn decoded_len(token: &str) -> Result<usize, PointerError> {
    check_escapes(token.as_bytes())?;
    let escapes = token.bytes().filter(|&byte| byte == b'~').count();
    Ok(token.len() - escapes)
}

/// Reads the reference token `token` into the front of `output`, with `~0` as
/// `~` and `~1` as `/`, and returns the number of bytes written. The escapes
/// are read from left to right, so `~01` reads as `~1`.
///
/// # Errors
///
/// Every refusal of [`decoded_len`], and [`PointerError::OutputTooShort`]
/// when `output` cannot hold the name. A refusal writes nothing.
pub fn decode_token_to_slice(token: &str, output: &mut [u8]) -> Result<usize, PointerError> {
    let needed = decoded_len(token)?;
    let available = output.len();
    let output = output
        .get_mut(..needed)
        .ok_or(PointerError::OutputTooShort { needed, available })?;
    let bytes = token.as_bytes();
    let (mut read, mut at) = (0, 0);
    while read < bytes.len() {
        let byte = if bytes[read] == b'~' {
            read += 2;
            if bytes[read - 1] == b'0' { b'~' } else { b'/' }
        } else {
            read += 1;
            bytes[read - 1]
        };
        output[at] = byte;
        at += 1;
    }
    Ok(needed)
}
