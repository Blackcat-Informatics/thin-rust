// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Links, citations and timestamps, each inside one line.
//!
//! Each form begins with a bracket. A search for its end stops at the next
//! bracket, except the one for the end of a description, which is kept.

use core::ops::Range;

use thin_rust_byte_search::{find_byte, find_byte2};

use crate::line::Line;
use crate::reader::Reader;
use crate::{EventKind, OrgError};

impl<S: AsRef<str>> Reader<'_, '_, S> {
    /// Reads the rest of a line from `from`, with its ending.
    pub(crate) fn inline(&mut self, line: &Line<'_>, from: usize) -> Result<(), OrgError> {
        let text = self.objects(from..line.stop)?;
        self.push(text..line.end, EventKind::Text)
    }

    /// Reads a part of a line.
    pub(crate) fn inline_between(&mut self, part: Range<usize>) -> Result<(), OrgError> {
        let end = part.end;
        let text = self.objects(part)?;
        self.push(text..end, EventKind::Text)
    }

    /// Adds the objects in `part` and the text before each. Returns where the text
    /// after the last one begins.
    fn objects(&mut self, part: Range<usize>) -> Result<usize, OrgError> {
        // Offsets below are in `source`, which ends with the part.
        let source = self.source.as_bytes().get(..part.end).unwrap_or_default();
        let mut scan = Scan {
            source,
            closing: None,
        };
        let mut text = part.start;
        let mut at = part.start;
        while let Some(found) = source.get(at..).and_then(|s| find_byte2(s, b'[', b'<')) {
            at += found;
            let Some((end, kind)) = scan.object(at) else {
                at += 1;
                continue;
            };
            self.push(text..at, EventKind::Text)?;
            self.push(at..end, kind)?;
            at = end;
            text = end;
        }
        Ok(text)
    }
}

struct Scan<'s> {
    source: &'s [u8],
    /// The last pair of closing brackets that was searched for, or the length of
    /// the source when there is none.
    closing: Option<usize>,
}

impl Scan<'_> {
    fn starts(&self, at: usize, prefix: &[u8]) -> bool {
        self.source
            .get(at..)
            .is_some_and(|rest| rest.starts_with(prefix))
    }

    /// The first byte at or after `at` that `stops`, or the length of the source.
    fn until(&self, at: usize, stops: impl Fn(u8) -> bool) -> usize {
        let rest = self.source.get(at..).unwrap_or_default();
        let found = rest.iter().position(|&b| stops(b)).unwrap_or(rest.len());
        #[cfg(test)]
        crate::work::visited(found + 1);
        at + found
    }

    /// The object that begins at `at`, with its end.
    fn object(&mut self, at: usize) -> Option<(usize, EventKind)> {
        if self.starts(at, b"[[") {
            self.link(at)
        } else if self.starts(at, b"[cite") {
            self.citation(at)
        } else {
            self.timestamp(at)
        }
    }

    fn link(&mut self, at: usize) -> Option<(usize, EventKind)> {
        let from = at + 2;
        let stop = self.until(from, |b| matches!(b, b'[' | b']'));
        if stop == from {
            return None;
        }
        let (end, description) = if self.starts(stop, b"]]") {
            (stop + 2, None)
        } else if self.starts(stop, b"][") {
            let text = stop + 2;
            let close = self.closing_pair(text);
            if close == text || close == self.source.len() {
                return None;
            }
            (close + 2, Some(text..close))
        } else {
            return None;
        };
        let attachment = self.starts(from, b"attachment:");
        let kind = EventKind::Link {
            path: from..stop,
            description,
            attachment,
        };
        Some((end, kind))
    }

    /// The first `]]` at or after `from`, or the length of the source. Each call
    /// asks for a later `from` than the last.
    fn closing_pair(&mut self, from: usize) -> usize {
        if let Some(found) = self.closing
            && found >= from
        {
            return found;
        }
        let mut at = from;
        while let Some(found) = self.source.get(at..).and_then(|s| find_byte(s, b']')) {
            #[cfg(test)]
            crate::work::visited(found + 1);
            at += found;
            if self.starts(at, b"]]") {
                self.closing = Some(at);
                return at;
            }
            at += 1;
        }
        #[cfg(test)]
        crate::work::visited(self.source.len().saturating_sub(at));
        self.closing = Some(self.source.len());
        self.source.len()
    }

    fn citation(&self, at: usize) -> Option<(usize, EventKind)> {
        let mut body = at + "[cite".len();
        if self.starts(body, b"/") {
            let colon = self.until(body + 1, |b| matches!(b, b':' | b'[' | b']' | b' ' | b'\t'));
            if colon == body + 1 {
                return None;
            }
            body = colon;
        }
        if !self.starts(body, b":") {
            return None;
        }
        let end = self.until(body + 1, |b| matches!(b, b'[' | b']'));
        let text = self.source.get(body + 1..end)?;
        let keyed = text
            .windows(2)
            .any(|pair| matches!(pair, [b'@', key] if !matches!(key, b' ' | b'\t')));
        (keyed && self.starts(end, b"]")).then_some((end + 1, EventKind::Citation))
    }

    fn timestamp(&self, at: usize) -> Option<(usize, EventKind)> {
        let active = self.starts(at, b"<");
        let close = if active { b'>' } else { b']' };
        let date = self.source.get(at + 1..at + 11)?;
        let shaped = date.iter().enumerate().all(|(i, b)| match i {
            4 | 7 => *b == b'-',
            _ => b.is_ascii_digit(),
        });
        let mut end = at + 11;
        if !shaped || !matches!(self.source.get(end), Some(&b) if b == b' ' || b == close) {
            return None;
        }
        end = self.until(end, |b| matches!(b, b'<' | b'>' | b'[' | b']'));
        if self.source.get(end) != Some(&close) {
            return None;
        }
        let repeater = self.repeater(at + 11..end);
        Some((end + 1, EventKind::Timestamp { active, repeater }))
    }

    /// The first word of `tail` that is a repeater.
    fn repeater(&self, tail: Range<usize>) -> Option<Range<usize>> {
        let mut at = tail.start;
        for word in self.source.get(tail)?.split(|b| matches!(b, b' ' | b'\t')) {
            let count = word
                .strip_prefix(b"++")
                .or_else(|| word.strip_prefix(b".+"))
                .or_else(|| word.strip_prefix(b"+"));
            if let Some([count @ .., b'h' | b'd' | b'w' | b'm' | b'y']) = count
                && !count.is_empty()
                && count.iter().all(u8::is_ascii_digit)
            {
                return Some(at..at + word.len());
            }
            at += word.len() + 1;
        }
        None
    }
}
