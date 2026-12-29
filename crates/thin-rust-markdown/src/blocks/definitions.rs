// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Link reference definitions at the start of a paragraph's text, and the parts
//! that inline links share with them.

use core::ops::Range;

use super::content::{is_escape, slice, tail};
use super::labels::LABEL_SPACE;
use super::lines::is_space_or_tab;
use super::work::step;

/// One definition, as ranges of the text.
pub(crate) struct Parsed {
    pub(crate) label: Range<usize>,
    pub(crate) destination: Range<usize>,
    pub(crate) title: Option<Range<usize>>,
    /// The end of its last line, before the LF.
    pub(crate) end: usize,
}

/// Most characters allowed between the brackets of a label.
const MAX_LABEL_CHARS: usize = 999;

/// The most parentheses that are open at once in a link destination. They keep a
/// run of unfinished links from being read once for each of them.
const MAX_PARENTHESES: usize = 32;

/// Parses a definition at `from`, the start of a line in `text`. Lines in
/// `text` are separated by LF and none is blank.
pub(crate) fn parse(text: &str, from: usize) -> Option<Parsed> {
    let label = label(text, skip_spaces(text, from))?;
    let colon = label.end + 1;
    if text.as_bytes().get(colon) != Some(&b':') {
        return None;
    }
    let (destination, after) = destination(text, skip_break(text, colon + 1))?;
    let gap = skip_break(text, after);
    if gap > after
        && let Some(title) = title(text, gap)
        && let Some(end) = line_end(text, title.end + 1)
    {
        return Some(Parsed {
            label,
            destination,
            title: Some(title),
            end,
        });
    }
    let end = line_end(text, after)?;
    Some(Parsed {
        label,
        destination,
        title: None,
        end,
    })
}

fn skip_spaces(text: &str, at: usize) -> usize {
    let end = text.len() - tail(text, at).trim_start_matches(is_space_or_tab).len();
    step(end - at + 1);
    end
}

/// Skips spaces, tabs and at most one line ending.
pub(crate) fn skip_break(text: &str, at: usize) -> usize {
    let at = skip_spaces(text, at);
    if text.as_bytes().get(at) == Some(&b'\n') {
        skip_spaces(text, at + 1)
    } else {
        at
    }
}

/// The end of the line, if only spaces and tabs remain on it.
fn line_end(text: &str, at: usize) -> Option<usize> {
    let end = skip_spaces(text, at);
    matches!(text.as_bytes().get(end), None | Some(b'\n')).then_some(end)
}

/// The range from `at` to the first unescaped character of `stops`, and that
/// character.
fn until(text: &str, at: usize, stops: &[u8]) -> Option<(Range<usize>, u8)> {
    let bytes = text.as_bytes();
    let mut i = at;
    let stop = loop {
        match bytes.get(i) {
            None => break None,
            Some(b'\\') if is_escape(bytes, i) => i += 2,
            Some(b) if stops.contains(b) => break Some((at..i, *b)),
            Some(_) => i += 1,
        }
    };
    step(i - at);
    stop
}

/// The text of the label whose `[` is at `open`.
pub(crate) fn label(text: &str, open: usize) -> Option<Range<usize>> {
    if text.as_bytes().get(open) != Some(&b'[') {
        return None;
    }
    let (range, stop) = until(text, open + 1, b"[]")?;
    let label = slice(text, range.clone());
    let valid = stop == b']'
        && label.contains(|c| !LABEL_SPACE.contains(&c))
        && label.chars().nth(MAX_LABEL_CHARS).is_none();
    valid.then_some(range)
}

/// The destination and the offset after it.
pub(crate) fn destination(text: &str, at: usize) -> Option<(Range<usize>, usize)> {
    let bytes = text.as_bytes();
    if bytes.get(at) == Some(&b'<') {
        let (range, stop) = until(text, at + 1, b"<>\n")?;
        let after = range.end + 1;
        return (stop == b'>').then_some((range, after));
    }
    let mut i = at;
    let mut open = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' if is_escape(bytes, i) => i += 1,
            b'(' if open == MAX_PARENTHESES => return None,
            b'(' => open += 1,
            b')' if open == 0 => break,
            b')' => open -= 1,
            b if b == b' ' || b.is_ascii_control() => break,
            _ => {}
        }
        i += 1;
    }
    step(i - at);
    (i > at && open == 0).then_some((at..i, i))
}

/// The text of the title that begins with the delimiter at `at`.
pub(crate) fn title(text: &str, at: usize) -> Option<Range<usize>> {
    let stops: &[u8] = match text.as_bytes().get(at)? {
        b'"' => b"\"",
        b'\'' => b"'",
        b'(' => b"()",
        _ => return None,
    };
    let (range, stop) = until(text, at + 1, stops)?;
    (stop != b'(').then_some(range)
}
