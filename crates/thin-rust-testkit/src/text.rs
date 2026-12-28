// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Text a test generates or reads: parser input nested to any depth, and a child
//! process's output.

use std::fmt;
use std::process::Output;

use crate::rng::SplitMix64;

/// `open` written `levels` times around `core`, closed by `close` written
/// `levels` times: a construct nested to any depth, built without recursion.
///
/// # Panics
/// If the result exceeds [`isize::MAX`] bytes.
#[must_use]
pub fn nested(open: &str, core: &str, close: &str, levels: usize) -> String {
    let width = open.len().saturating_add(close.len());
    if width == 0 {
        return core.to_owned();
    }
    let mut out = String::with_capacity(width.saturating_mul(levels).saturating_add(core.len()));
    for _ in 0..levels {
        out.push_str(open);
    }
    out.push_str(core);
    for _ in 0..levels {
        out.push_str(close);
    }
    out
}

/// `len` bytes of space-separated lowercase words drawn from `rng`, over letters
/// without `b`, `d`, `f`, `q` or digits. A search benchmark plants its needles
/// in it, so `needle`, `foo`, `bar`, dates and addresses occur only where the
/// benchmark puts them.
#[must_use]
pub fn lowercase_filler(rng: &mut SplitMix64, len: usize) -> String {
    const LETTERS: &[u8] = b"aceghijklmnoprstuvwxyz";
    let mut text = String::with_capacity(len + 8);
    while text.len() < len {
        for _ in 0..2 + rng.below_usize(8) {
            text.push(char::from(LETTERS[rng.below_usize(LETTERS.len())]));
        }
        text.push(' ');
    }
    text.truncate(len);
    text
}

/// Space-separated English-like words, at least `bytes` long, cycling
/// deterministically through ten words that include `node`, `graph` and
/// `alpha`: realistic prose for a pattern that must scan all of it.
#[must_use]
pub fn word_prose(bytes: usize) -> String {
    const WORDS: [&str; 10] = [
        "gamma", "graph", "beta", "rdf", "pattern", "shape", "delta", "alpha", "node", "sparql",
    ];
    let mut text = String::with_capacity(bytes + 16);
    let mut index = 0_usize;
    while text.len() < bytes {
        if !text.is_empty() {
            text.push(' ');
        }
        text.push_str(WORDS[(index * 7 + index / 3) % WORDS.len()]);
        index += 1;
    }
    text
}

/// Exactly `bytes` deterministic ASCII `a` and `b` characters, about half each.
///
/// # Panics
/// If `bytes` exceeds [`isize::MAX`].
#[must_use]
pub fn binary_text(bytes: usize, seed: u64) -> String {
    let mut letters = crate::rng::splitmix64_bytes(bytes, seed);
    for byte in &mut letters {
        *byte = b'a' + (*byte & 1);
    }
    String::from_utf8(letters).expect("the alphabet is ASCII")
}

/// Borrow a child process's `stdout` without copying.
///
/// # Errors
/// Returns the offset of invalid UTF-8 in the stream.
pub fn stdout_str(output: &Output) -> Result<&str, std::str::Utf8Error> {
    str::from_utf8(&output.stdout)
}

/// Take ownership of a child process's `stdout` buffer without copying.
/// Discards the other stream and exit status.
///
/// # Errors
/// Returns the original stream on invalid UTF-8.
pub fn into_stdout_utf8(output: Output) -> Result<String, std::string::FromUtf8Error> {
    String::from_utf8(output.stdout)
}

/// stdout of a child process's [`Output`], which must be UTF-8.
///
/// # Panics
///
/// If it is not UTF-8.
#[must_use]
pub fn stdout_utf8(output: &Output) -> String {
    stdout_str(output).expect("utf-8 stdout").to_owned()
}

/// Borrow a child process's `stderr` without copying.
///
/// # Errors
/// Returns the offset of invalid UTF-8 in the stream.
pub fn stderr_str(output: &Output) -> Result<&str, std::str::Utf8Error> {
    str::from_utf8(&output.stderr)
}

/// Take ownership of a child process's `stderr` buffer without copying.
/// Discards the other stream and exit status.
///
/// # Errors
/// Returns the original stream on invalid UTF-8.
pub fn into_stderr_utf8(output: Output) -> Result<String, std::string::FromUtf8Error> {
    String::from_utf8(output.stderr)
}

/// stderr of a child process's [`Output`], which must be UTF-8.
///
/// # Panics
///
/// If it is not UTF-8.
#[must_use]
pub fn stderr_utf8(output: &Output) -> String {
    stderr_str(output).expect("utf-8 stderr").to_owned()
}

/// `bytes` as rows of sixteen lowercase hex octets, each row led by its
/// hexadecimal offset in at least four digits.
///
/// # Panics
///
/// If the resulting string exceeds [`isize::MAX`] bytes.
#[must_use]
pub fn hex_dump(bytes: &[u8]) -> String {
    let rows = bytes.len().div_ceil(16);
    let mut len = bytes.len().saturating_mul(3).saturating_add(rows * 6);
    // Each row at or past offset 0x10000 needs a fifth digit, each at
    // or past 0x100000 needs a sixth, and so on.
    let mut wider = 0x1_0000 / 16;
    while wider < rows {
        len = len.saturating_add(rows - wider);
        wider *= 16;
    }
    let mut out = String::with_capacity(len);
    write_hex_dump(&mut out, bytes).expect("writing to a string");
    out
}

/// Writes [`hex_dump`]'s rows to `out` without allocating a string for the dump.
/// An empty slice writes nothing.
///
/// # Errors
///
/// Returns the first error from `out`, which may already hold part of a row.
pub fn write_hex_dump(out: &mut (impl fmt::Write + ?Sized), bytes: &[u8]) -> fmt::Result {
    for (row, chunk) in bytes.chunks(16).enumerate() {
        write!(out, "{:04x}:", row * 16)?;
        let mut spaced = [b' '; 49];
        out.write_str(row_bytes(chunk, &mut spaced))?;
    }
    Ok(())
}

/// A space before each octet and a newline after the last one.
fn row_bytes<'a>(chunk: &[u8], spaced: &'a mut [u8; 49]) -> &'a str {
    let mut digits = [0; 32];
    let hex = thin_rust_hex::encode_to_slice(chunk, &mut digits).expect("two digits per byte");
    for (pair, slot) in hex
        .as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .zip(spaced.as_chunks_mut::<3>().0)
    {
        slot[1..].copy_from_slice(pair);
    }
    let end = 3 * chunk.len();
    spaced[end] = b'\n';
    str::from_utf8(&spaced[..=end]).expect("ASCII hex and spaces")
}
