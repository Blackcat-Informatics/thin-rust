// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Source lines, and a cursor that treats tabs as tab stops of four columns.

use super::content::{slice, tail};
use super::tree::Line;
use super::work::step;

/// One line of the source, as absolute offsets.
#[derive(Clone, Copy)]
pub(crate) struct SourceLine {
    pub(crate) number: usize,
    start: usize,
    /// End of the text, before the line ending.
    pub(crate) end: usize,
    /// End of the line ending.
    pub(crate) next: usize,
    /// A thematic break starts at `i` iff the byte at `i` is `marker` and
    /// `i` lies in this inclusive range.
    thematic: Option<(u8, usize, usize)>,
}

/// Splits at LF, CR LF and CR. A final line ending opens no further line.
pub(crate) fn split(source: &str) -> impl Iterator<Item = SourceLine> + '_ {
    let mut start = 0;
    let mut number = 0;
    core::iter::from_fn(move || {
        if start >= source.len() {
            return None;
        }
        let rest = tail(source, start);
        let end = start + rest.find(['\n', '\r']).unwrap_or(rest.len());
        let ending = match &source.as_bytes()[end..] {
            [b'\r', b'\n', ..] => 2,
            [_, ..] => 1,
            [] => 0,
        };
        let line = SourceLine {
            number,
            start,
            end,
            next: end + ending,
            thematic: thematic_range(&source.as_bytes()[..end], start),
        };
        step(line.next - start);
        start = line.next;
        number += 1;
        Some(line)
    })
}

/// The part of a line that ends at the end of `bytes` and holds one marker
/// character, spaces and tabs, with at least three markers; found once for
/// each line.
fn thematic_range(bytes: &[u8], start: usize) -> Option<(u8, usize, usize)> {
    let mut marker = None;
    let mut count = 0;
    let mut third_last = 0;
    let mut from = bytes.len();
    for i in (start..bytes.len()).rev() {
        match bytes[i] {
            b' ' | b'\t' => {}
            b @ (b'-' | b'_' | b'*') if marker.is_none_or(|m| m == b) => {
                marker = Some(b);
                count += 1;
                if count == 3 {
                    third_last = i;
                }
            }
            _ => break,
        }
        from = i;
    }
    marker.filter(|_| count >= 3).map(|m| (m, from, third_last))
}

/// Position in a line, as a source offset and a column.
#[derive(Clone, Copy)]
pub(crate) struct Cursor<'a> {
    source: &'a str,
    pub(crate) line: SourceLine,
    pos: usize,
    column: usize,
    /// The tab at `pos` is partly consumed.
    partial: bool,
    /// Offset and column of the next character that is no space or tab.
    next: (usize, usize),
}

impl<'a> Cursor<'a> {
    pub(crate) fn new(source: &'a str, line: SourceLine) -> Self {
        let mut cursor = Cursor {
            source,
            line,
            pos: line.start,
            column: 0,
            partial: false,
            next: (0, 0),
        };
        cursor.scan();
        cursor
    }

    fn scan(&mut self) {
        let (mut pos, mut column) = (self.pos, self.column);
        for &b in &self.source.as_bytes()[self.pos..self.line.end] {
            match b {
                b' ' => column += 1,
                b'\t' => column += 4 - column % 4,
                _ => break,
            }
            pos += 1;
        }
        step(pos - self.pos + 1);
        self.next = (pos, column);
    }

    /// Columns of spaces and tabs ahead.
    pub(crate) fn indent(&self) -> usize {
        self.next.1 - self.column
    }

    pub(crate) fn is_blank(&self) -> bool {
        self.next.0 == self.line.end
    }

    /// Source offset of the next character that is no space or tab.
    pub(crate) fn next_offset(&self) -> usize {
        self.next.0
    }

    /// Source offset of the cursor.
    pub(crate) fn offset(&self) -> usize {
        self.pos
    }

    /// The text from the next character that is no space or tab.
    pub(crate) fn after_indent(&self) -> &'a str {
        slice(self.source, self.next.0..self.line.end)
    }

    /// The thematic break test at the next character, in constant time.
    pub(crate) fn at_thematic_break(&self) -> bool {
        let i = self.next.0;
        self.line.thematic.is_some_and(|(marker, from, to)| {
            (from..=to).contains(&i) && self.source.as_bytes()[i] == marker
        })
    }

    /// Consumes up to `count` columns of spaces and tabs.
    pub(crate) fn skip_columns(&mut self, mut count: usize) {
        while count > 0 && self.pos < self.next.0 {
            step(1);
            let width = if self.source.as_bytes()[self.pos] == b'\t' {
                4 - self.column % 4
            } else {
                1
            };
            self.partial = count < width;
            if self.partial {
                self.column += count;
                return;
            }
            self.column += width;
            self.pos += 1;
            count -= width;
        }
    }

    /// Consumes the indentation and then `bytes` ASCII characters, no tabs.
    pub(crate) fn skip_marker(&mut self, bytes: usize) {
        self.pos = self.next.0 + bytes;
        self.column = self.next.1 + bytes;
        self.partial = false;
        self.scan();
    }

    /// The remaining line, with the rest of a partly consumed tab as columns.
    pub(crate) fn rest(&self) -> Line {
        let (start, columns) = if self.partial {
            (self.pos + 1, [4, 3, 2, 1][self.column % 4])
        } else {
            (self.pos, 0)
        };
        self.line_from(start, columns)
    }

    /// The remaining line without its indentation.
    pub(crate) fn trimmed(&self) -> Line {
        self.line_from(self.next.0, 0)
    }

    fn line_from(&self, start: usize, columns: u8) -> Line {
        Line {
            text: start..self.line.end,
            ending: self.line.end..self.line.next,
            columns,
        }
    }
}

pub(crate) fn is_space_or_tab(c: char) -> bool {
    c == ' ' || c == '\t'
}
