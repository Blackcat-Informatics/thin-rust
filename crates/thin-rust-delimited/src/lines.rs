// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Plain text with no field grammar.

use crate::{Error, Kind};
use core::{ops::Range, str::SplitInclusive};

/// One contiguous part of the original UTF-8 text.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Line<'a> {
    /// Original half-open range including the separator, when present.
    pub range: Range<usize>,
    /// Input at that range. CR and an initial byte order mark are preserved.
    pub value: &'a str,
    /// The original ending, empty on an unterminated last line.
    /// For LF separation this reports CRLF when the LF follows CR.
    pub ending: &'a str,
}

/// Ordered lines of a string. Empty input yields no lines.
#[derive(Clone, Debug)]
pub struct Lines<'a> {
    parts: SplitInclusive<'a, char>,
    separator: char,
    offset: usize,
}

/// Split after each occurrence of one ASCII byte. The separator belongs to
/// the preceding line. A trailing separator creates no extra empty line.
///
/// # Errors
/// Return [`Kind::Dialect`] for a non-ASCII separator.
pub fn lines(text: &str, separator: u8) -> Result<Lines<'_>, Error> {
    if !separator.is_ascii() {
        return Err(Error::at(Kind::Dialect, 0));
    }
    let separator = char::from(separator);
    Ok(Lines {
        parts: text.split_inclusive(separator),
        separator,
        offset: 0,
    })
}

impl<'a> Iterator for Lines<'a> {
    type Item = Line<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        let value = self.parts.next()?;
        let start = self.offset;
        self.offset += value.len();
        let size = if self.separator == '\n' && value.ends_with("\r\n") {
            2
        } else {
            usize::from(value.ends_with(self.separator))
        };
        let (_, ending) = value.split_at(value.len() - size);
        Some(Line {
            range: start..self.offset,
            value,
            ending,
        })
    }
}

/// Whether the first character is the Unicode byte order mark.
#[must_use]
pub fn leading_mark(text: &str) -> bool {
    text.as_bytes().starts_with(crate::MARK)
}

/// Whether one text can represent one line when joined with its neighbours.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LineForm {
    /// The separator occurs only as the final byte.
    Terminated,
    /// No separator. Such a line can appear only at the end.
    Unterminated,
    /// The empty string represents no line.
    Empty,
    /// The text spans multiple lines.
    SeparatorInside,
}

/// Classify a proposed line, retaining its terminator as content.
///
/// # Errors
/// Refuse a non-ASCII separator with [`Kind::Dialect`].
pub fn line_form(text: &str, separator: u8) -> Result<LineForm, Error> {
    let mut parts = lines(text, separator)?;
    Ok(match parts.next() {
        None => LineForm::Empty,
        Some(first) if first.range.end < text.len() => LineForm::SeparatorInside,
        Some(first) if first.ending.is_empty() => LineForm::Unterminated,
        Some(_) => LineForm::Terminated,
    })
}
