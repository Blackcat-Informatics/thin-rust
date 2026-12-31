// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The text of a leaf block, and the way from it back to the source.

use alloc::string::String;
use alloc::vec::Vec;
use core::ops::Range;

use super::lines::is_space_or_tab;
use super::tree::Line;
use super::work::step;

/// Appends the text of a named character reference; false if the name is
/// unknown.
pub(crate) type Names<'n> = &'n dyn Fn(&str, &mut String) -> bool;

/// The one place that slices a `str`.
///
/// # Panics
///
/// If `range` is out of bounds or splits a character.
#[expect(
    clippy::string_slice,
    reason = "the helper that all slicing goes through"
)]
pub(crate) fn slice(text: &str, range: Range<usize>) -> &str {
    &text[range]
}

/// The text from `at` on.
pub(crate) fn tail(text: &str, at: usize) -> &str {
    slice(text, at..text.len())
}

/// A piece of text: a range of the source, a range of the caller's `extra`
/// string, or itself.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Str {
    Source(usize, usize),
    Extra(usize, usize),
    Fixed(&'static str),
}

/// Whether the backslash at `at` stands before a character that it escapes.
pub(crate) fn is_escape(bytes: &[u8], at: usize) -> bool {
    bytes.get(at + 1).is_some_and(u8::is_ascii_punctuation)
}

/// Reads the character reference whose `&` is at `at`, appends its text to
/// `out` and gives the offset after its `;`. None, with `out` unchanged, if
/// it is none.
pub(crate) fn reference(
    text: &str,
    at: usize,
    names: Names<'_>,
    out: &mut String,
) -> Option<usize> {
    let bytes = text.as_bytes();
    let (start, most, digit): (_, _, fn(&u8) -> bool) = match bytes.get(at + 1..)? {
        [b'#', b'x' | b'X', ..] => (at + 3, 6, u8::is_ascii_hexdigit),
        [b'#', ..] => (at + 2, 7, u8::is_ascii_digit),
        _ => (at + 1, usize::MAX, u8::is_ascii_alphanumeric),
    };
    let len = bytes[start..].iter().take_while(|b| digit(b)).count();
    step(len + 1);
    let end = start + len;
    if len == 0 || len > most || bytes.get(end) != Some(&b';') {
        return None;
    }
    let body = slice(text, start..end);
    let radix = match most {
        6 => 16,
        7 => 10,
        _ => {
            let before = out.len();
            if !names(body, out) {
                out.truncate(before);
                return None;
            }
            return Some(end + 1);
        }
    };
    let c = u32::from_str_radix(body, radix)
        .ok()
        .and_then(char::from_u32)
        .filter(|&c| c != '\0');
    out.push(c.unwrap_or(char::REPLACEMENT_CHARACTER));
    Some(end + 1)
}

/// Text that comes from one place in the source: unchanged from there, or a
/// fixed string that stands for it.
#[derive(Debug)]
struct Piece {
    /// Offset in the text.
    at: usize,
    source: Range<usize>,
    text: Str,
}

/// The text of one leaf block or table cell. A value is reused from block to
/// block.
#[derive(Debug, Default)]
pub(crate) struct Content {
    /// In order, none empty; source pieces that touch are one.
    pieces: Vec<Piece>,
    /// The text, unless one source piece holds all of it.
    joined: String,
    len: usize,
    /// Source offset for a text without pieces.
    origin: usize,
}

impl Content {
    pub(crate) fn capacity_bytes(&self) -> usize {
        self.pieces.capacity() * size_of::<Piece>() + self.joined.capacity()
    }

    /// Lines of a paragraph, heading, info string or definition: joined by
    /// LF, last line right-trimmed.
    pub(crate) fn read_text(&mut self, source: &str, lines: &[Line]) {
        self.clear(lines.first().map_or(0, |line| line.text.start));
        if let Some((last, others)) = lines.split_last() {
            for line in others {
                self.push_line(source, line);
                self.push_ending(source, line);
            }
            let text = slice(source, last.text.clone()).trim_end_matches(is_space_or_tab);
            let end = last.text.start + text.len();
            self.push_line(
                source,
                &Line {
                    text: last.text.start..end,
                    next: end,
                    columns: last.columns,
                },
            );
        }
        self.join(source);
    }

    /// Lines of a code or HTML block: leftover tab columns as spaces, endings
    /// as LF.
    pub(crate) fn read_literal(&mut self, source: &str, lines: &[Line]) {
        self.clear(lines.first().map_or(0, |line| line.text.start));
        for line in lines {
            self.push_line(source, line);
            self.push_ending(source, line);
        }
        self.join(source);
    }

    /// One table cell: `\|` becomes `|`; everything else is unchanged.
    pub(crate) fn read_cell(&mut self, source: &str, cell: Range<usize>) {
        self.clear(cell.start);
        let mut from = cell.start;
        for (at, _) in slice(source, cell.clone()).match_indices("\\|") {
            self.push_text(source, from..cell.start + at);
            from = cell.start + at + 1;
        }
        self.push_text(source, from..cell.end);
        self.join(source);
    }

    /// The joined text. Borrows from the source if it stands there in one
    /// piece.
    pub(crate) fn text<'t>(&'t self, source: &'t str) -> &'t str {
        match self.pieces.as_slice() {
            [
                Piece {
                    text: Str::Source(start, end),
                    ..
                },
            ] => slice(source, *start..*end),
            _ => &self.joined,
        }
    }

    /// The pieces in order, each with its source range. For literal blocks.
    pub(crate) fn parts(&self) -> impl Iterator<Item = (Range<usize>, Str)> {
        self.pieces
            .iter()
            .map(|piece| (piece.source.clone(), piece.text))
    }

    /// The source range of a range of the text. A character that stands for
    /// other source bytes (CR LF, U+0000) maps to all of them.
    pub(crate) fn range(&self, range: &Range<usize>) -> Range<usize> {
        let start = match self.piece(range.start) {
            None => self.origin,
            Some(piece) => match piece.text {
                Str::Source(start, _) => start + range.start - piece.at,
                _ if range.start == self.len => piece.source.end,
                _ => piece.source.start,
            },
        };
        if range.is_empty() {
            return start..start;
        }
        let end = match self.piece(range.end - 1) {
            None => self.origin,
            Some(piece) => match piece.text {
                Str::Source(start, _) => start + range.end - piece.at,
                _ => piece.source.end,
            },
        };
        start..end
    }

    /// A range of the text, as `Str::Source` where the source holds it
    /// unchanged, otherwise appended to `extra`.
    pub(crate) fn part(&self, source: &str, range: Range<usize>, extra: &mut String) -> Str {
        let unchanged = range.is_empty()
            || self
                .piece(range.start)
                .is_some_and(|piece| match piece.text {
                    Str::Source(start, end) => range.end - piece.at <= end - start,
                    _ => false,
                });
        if unchanged {
            let place = self.range(&range);
            return Str::Source(place.start, place.end);
        }
        let from = extra.len();
        extra.push_str(slice(self.text(source), range));
        Str::Extra(from, extra.len())
    }

    /// `prefix` and a range of the text with character references decoded
    /// and, if `escapes`, backslash escapes resolved. `outside` is the source
    /// and the named references. Same borrowing rule as [`Content::part`].
    pub(crate) fn decoded(
        &self,
        outside: (&str, Names<'_>),
        range: Range<usize>,
        prefix: &str,
        escapes: bool,
        extra: &mut String,
    ) -> Str {
        let (source, names) = outside;
        let text = slice(self.text(source), range.clone());
        let bytes = text.as_bytes();
        step(bytes.len());
        let from = extra.len();
        extra.push_str(prefix);
        let mut changed = !prefix.is_empty();
        // `extra` holds the text before `copied`.
        let (mut at, mut copied) = (0, 0);
        while at < bytes.len() {
            match bytes[at] {
                b'\\' if escapes && is_escape(bytes, at) => {
                    extra.push_str(slice(text, copied..at));
                    copied = at + 1;
                    at += 2;
                    changed = true;
                }
                b'&' => {
                    extra.push_str(slice(text, copied..at));
                    copied = at;
                    if let Some(end) = reference(text, at, names, extra) {
                        copied = end;
                        at = end;
                        changed = true;
                    } else {
                        at += 1;
                    }
                }
                _ => at += 1,
            }
        }
        if !changed {
            extra.truncate(from);
            return self.part(source, range, extra);
        }
        extra.push_str(tail(text, copied));
        Str::Extra(from, extra.len())
    }

    fn clear(&mut self, origin: usize) {
        self.pieces.clear();
        self.joined.clear();
        self.len = 0;
        self.origin = origin;
    }

    /// The piece that holds the character at `at`; the last one for the end
    /// of the text.
    fn piece(&self, at: usize) -> Option<&Piece> {
        let after = self.pieces.partition_point(|piece| piece.at <= at);
        self.pieces.get(after.checked_sub(1)?)
    }

    fn push_line(&mut self, source: &str, line: &Line) {
        if line.columns > 0 {
            let tab = line.text.start - 1..line.text.start;
            self.push_fixed(tab, slice("   ", 0..usize::from(line.columns)));
        }
        self.push_text(source, line.text.clone());
    }

    fn push_ending(&mut self, source: &str, line: &Line) {
        let ending = line.text.end..line.next;
        match slice(source, ending.clone()) {
            "" => {}
            "\n" => self.push_source(ending),
            _ => self.push_fixed(ending, "\n"),
        }
    }

    /// Pushes source text with `U+0000` replaced.
    fn push_text(&mut self, source: &str, range: Range<usize>) {
        step(range.len());
        let mut from = range.start;
        for (at, _) in slice(source, range.clone()).match_indices('\0') {
            let at = range.start + at;
            self.push_source(from..at);
            self.push_fixed(at..at + 1, "\u{FFFD}");
            from = at + 1;
        }
        self.push_source(from..range.end);
    }

    fn push_source(&mut self, range: Range<usize>) {
        if range.is_empty() {
            return;
        }
        let at = self.len;
        self.len += range.len();
        if let Some(Piece {
            source,
            text: Str::Source(_, end),
            ..
        }) = self.pieces.last_mut()
            && *end == range.start
        {
            *end = range.end;
            source.end = range.end;
            return;
        }
        self.pieces.push(Piece {
            at,
            text: Str::Source(range.start, range.end),
            source: range,
        });
    }

    fn push_fixed(&mut self, source: Range<usize>, text: &'static str) {
        self.pieces.push(Piece {
            at: self.len,
            source,
            text: Str::Fixed(text),
        });
        self.len += text.len();
    }

    fn join(&mut self, source: &str) {
        if let [
            Piece {
                text: Str::Source(..),
                ..
            },
        ] = self.pieces.as_slice()
        {
            return;
        }
        step(self.len);
        self.joined.reserve(self.len);
        for piece in &self.pieces {
            match piece.text {
                Str::Fixed(text) => self.joined.push_str(text),
                _ => self.joined.push_str(slice(source, piece.source.clone())),
            }
        }
    }
}
