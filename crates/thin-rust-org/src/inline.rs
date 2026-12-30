// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The forms inside a line: links, citations and timestamps, and the counter and the
//! checkbox of a list item.

use thin_rust_byte_search::{find_byte, find_byte2};

use crate::OrgError;
use crate::event::{Checkbox, EventKind};
use crate::scan::{Next, is_number, passed, skip_blanks, tick, word_end};

/// The styles of a citation that the reader accepts.
const STYLES: [&[u8]; 2] = [b"nil", b"noauthor/bare"];
const ATTACHMENT: &[u8] = b"attachment:";

/// A form and where it ends.
pub(crate) type Form = Option<(EventKind, usize)>;

/// The searches for closing marks in one line.
pub(crate) struct Inline<'a> {
    /// The source up to the end of the text.
    line: &'a [u8],
    bracket: Next,
    pair: Next,
    angle: Next,
    colon: Next,
}

impl<'a> Inline<'a> {
    pub(crate) const fn new(line: &'a [u8]) -> Self {
        Self {
            line,
            bracket: Next::new(b']', false),
            pair: Next::new(b']', true),
            angle: Next::new(b'>', false),
            colon: Next::new(b':', false),
        }
    }

    /// The next opening bracket at or after `from`.
    pub(crate) fn opening(&self, from: usize) -> Option<usize> {
        let rest = &self.line[from..];
        let length = find_byte2(rest, b'[', b'<');
        tick(passed(length, rest.len()));
        length.map(|length| from + length)
    }

    /// The form that starts at the opening bracket `open`. The positions of a line come
    /// in order.
    pub(crate) fn form(&mut self, open: usize) -> Result<Form, OrgError> {
        let rest = &self.line[open..];
        if rest.starts_with(b"[[") {
            Ok(self.link(open))
        } else if rest.starts_with(b"[cite") {
            self.citation(open)
        } else if has_shape(&rest[1..], DATE) {
            self.timestamp(open)
        } else {
            Ok(None)
        }
    }

    fn link(&mut self, open: usize) -> Form {
        let start = open + 2;
        // Only `open + 1` can start another form before the bracket that ends the path,
        // and that form does not read a path. So each byte is read once here.
        let found = find_byte2(&self.line[start..], b'[', b']');
        tick(passed(found, self.line.len() - start));
        let length = found?;
        let stop = start + length;
        if length == 0 {
            return None;
        }
        let (description, end) = if self.line[stop..].starts_with(b"]]") {
            (None, stop + 2)
        } else if self.line[stop..].starts_with(b"][") {
            let from = stop + 2;
            let close = self.pair.after(self.line, from)?;
            if close == from {
                return None;
            }
            (Some(from..close), close + 2)
        } else {
            return None;
        };
        let kind = if self.line[start..stop].starts_with(ATTACHMENT) {
            EventKind::AttachmentLink {
                path: start + ATTACHMENT.len()..stop,
                description,
            }
        } else {
            EventKind::Link {
                path: start..stop,
                description,
            }
        };
        Some((kind, end))
    }

    fn citation(&mut self, open: usize) -> Result<Form, OrgError> {
        let mark = open + b"[cite".len();
        let from = mark + 1;
        let (style, content) = match self.line.get(mark) {
            Some(b':') => (None, from),
            Some(b'/') => match self.colon.after(self.line, from) {
                Some(colon) => (Some(from..colon), colon + 1),
                None => return Ok(None),
            },
            _ => return Ok(None),
        };
        let Some(close) = self.bracket.after(self.line, from) else {
            return Ok(None);
        };
        // The bracket closes before the colon, so there is no style.
        if close < content {
            return Ok(None);
        }
        if let Some(style) = &style
            && !STYLES.contains(&&self.line[style.clone()])
        {
            return Err(OrgError::UndecidedSpelling {
                offset: style.start,
            });
        }
        let content = content..close;
        Ok(Some((EventKind::Citation { style, content }, close + 1)))
    }

    fn timestamp(&mut self, open: usize) -> Result<Form, OrgError> {
        let active = self.line[open] == b'<';
        let from = open + 1 + DATE.len();
        let closing = if active {
            &mut self.angle
        } else {
            &mut self.bracket
        };
        let Some(close) = closing.after(self.line, from) else {
            return Ok(None);
        };
        match after_date(self.line, active, from, close) {
            Ok(kind) => Ok(Some((kind, close + 1))),
            Err(offset) => Err(OrgError::UndecidedSpelling { offset }),
        }
    }
}

/// The shape of a date, with a zero for each digit.
const DATE: &[u8] = b"0000-00-00";
/// The shape of a time.
const TIME: &[u8] = b"00:00";
/// The shape of a time with its span.
const SPAN: &[u8] = b"00:00-00:00";

/// Whether `bytes` starts with `shape`.
fn has_shape(bytes: &[u8], shape: &[u8]) -> bool {
    bytes.len() >= shape.len()
        && shape.iter().zip(bytes).all(|(&expected, &byte)| {
            if expected == b'0' {
                byte.is_ascii_digit()
            } else {
                byte == expected
            }
        })
}

/// Read the day word, the time and the repeater between the date and the closing
/// bracket. An error is the first position that none of them allows.
fn after_date(line: &[u8], active: bool, from: usize, close: usize) -> Result<EventKind, usize> {
    let mut at = from;
    let mut day = false;
    let mut time = None;
    let mut repeater = None;
    while at < close {
        let start = skip_blanks(line, at, close);
        if start == at || start == close {
            return Err(at);
        }
        let end = word_end(line, start, close);
        let word = &line[start..end];
        if repeater.is_some() {
            return Err(start);
        } else if is_repeater(word) {
            repeater = Some(start..end);
        } else if time.is_some() {
            return Err(start);
        } else if has_shape(word, TIME) {
            let shape = if has_shape(word, SPAN) { SPAN } else { TIME };
            if word.len() > shape.len() {
                return Err(start + shape.len());
            }
            time = Some(start..end);
        } else if !day && {
            tick(word.len());
            word.iter().all(u8::is_ascii_alphabetic)
        } {
            day = true;
        } else {
            return Err(start);
        }
        at = end;
    }
    Ok(EventKind::Timestamp {
        active,
        time,
        repeater,
    })
}

fn is_repeater(word: &[u8]) -> bool {
    tick(word.len());
    matches!(word, [b'+', number @ .., b'h' | b'd' | b'w' | b'm' | b'y'] if is_number(number))
}

/// The counter of a list item at `open`.
pub(crate) fn counter(line: &[u8], open: usize) -> Result<Form, OrgError> {
    let rest = &line[open..];
    if !rest.starts_with(b"[@") {
        return Ok(None);
    }
    let found = find_byte(rest, b']');
    tick(passed(found, rest.len()));
    let Some(length) = found else {
        return Ok(None);
    };
    let close = open + length;
    let start = open + 2;
    let value = match &line[start..close] {
        b"a" | b"b" => start..close,
        b"start:3" => start + b"start:".len()..close,
        // The digits stay bytes of the source, so their number has no bound of its own.
        digits => {
            tick(digits.len());
            if !is_number(digits) {
                return Err(OrgError::UndecidedSpelling { offset: open });
            }
            start..close
        }
    };
    Ok(Some((EventKind::ListCounter { value }, close + 1)))
}

/// The checkbox of a list item at `open`.
pub(crate) fn checkbox(line: &[u8], open: usize) -> Result<Form, OrgError> {
    let state = match line[open..] {
        [b'[', b' ', b']', ..] => Checkbox::Unchecked,
        [b'[', b'-', b']', ..] => Checkbox::Partial,
        [b'[', b'X', b']', ..] => Checkbox::Checked,
        [b'[', b'x', b']', ..] => return Err(OrgError::UndecidedSpelling { offset: open }),
        _ => return Ok(None),
    };
    Ok(Some((EventKind::Checkbox(state), open + 3)))
}
