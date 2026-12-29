// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The parts of a heading line.

use core::ops::Range;

use crate::chars::is_tag;
use crate::line::Line;
use crate::reader::Reader;
use crate::{EventKind, OrgError};

impl<S: AsRef<str>> Reader<'_, '_, S> {
    /// Reads a line of `level` stars and a space.
    pub(crate) fn heading(&mut self, line: &Line<'_>, level: usize) -> Result<(), OrgError> {
        if level > self.limits.level {
            return Err(OrgError::HeadingTooDeep {
                offset: line.start,
                limit: self.limits.level,
            });
        }
        while self.headings.last().is_some_and(|&(open, _)| open >= level) {
            self.headings.pop();
        }
        let parent = self.headings.last().map(|&(_, event)| event);
        self.headings.push((level, self.count()));

        let head = line.skip_blanks(line.start + level);
        let word = self.task_word(line, head);
        let after_word = word.as_ref().map_or(head, |w| line.skip_blanks(w.end));
        let cookie = priority(line, after_word);
        let after_cookie = cookie
            .as_ref()
            .map_or(after_word, |value| line.skip_blanks(value.end + 1));
        let tags = tags(line, after_cookie);
        let stop = tags.as_ref().map_or(line.stop, |tags| tags.start);
        let title = line.trim(after_cookie..stop);

        self.push(
            line.start..head,
            EventKind::Heading {
                level,
                parent,
                title,
            },
        )?;
        if let Some(word) = word {
            self.push(head..after_word, EventKind::TaskWord { word })?;
        }
        if let Some(value) = cookie {
            self.push(after_word..after_cookie, EventKind::Priority { value })?;
        }
        let Some(tags) = tags else {
            return self.inline(line, after_cookie);
        };
        self.inline_between(after_cookie..tags.start)?;
        // Each tag ends at a colon, and the first one begins at one.
        let mut from = tags.start;
        let mut name = from + 1;
        for (at, _) in line.text(tags.clone()).match_indices(':').skip(1) {
            let colon = tags.start + at;
            self.push(from..colon + 1, EventKind::Tag { name: name..colon })?;
            from = colon + 1;
            name = from;
        }
        self.push(tags.end..line.end, EventKind::Text)
    }

    /// The task word at `at`, which a space or the line end follows.
    fn task_word(&self, line: &Line<'_>, at: usize) -> Option<Range<usize>> {
        let rest = line.text(at..line.stop);
        let token = rest.split_once(' ').map_or(rest, |(token, _)| token);
        self.words
            .iter()
            .any(|word| word.as_ref() == token)
            .then(|| at..at + token.len())
    }
}

/// The value of a priority cookie at `at`.
fn priority(line: &Line<'_>, at: usize) -> Option<Range<usize>> {
    let from = at + 2;
    if line.text(at..from) != "[#" {
        return None;
    }
    let mut end = from;
    while end < from + 2 && line.byte(end).is_some_and(|b| b.is_ascii_digit()) {
        end += 1;
    }
    let number = match line.text(from..end).as_bytes() {
        [_] => true,
        [first, _] => *first != b'0' && line.text(from..end).parse::<u8>().is_ok_and(|n| n <= 64),
        _ => false,
    };
    if end == from && line.byte(end).is_some_and(|b| b.is_ascii_alphabetic()) {
        end += 1;
    } else if !number {
        return None;
    }
    (line.byte(end) == Some(b']')).then_some(from..end)
}

/// The last word of the line from `from`, if it is a list of tags.
fn tags(line: &Line<'_>, from: usize) -> Option<Range<usize>> {
    let rest = line.trim(from..line.stop);
    let text = line.text(rest.clone());
    let start = rest.start + text.rfind([' ', '\t']).map_or(0, |blank| blank + 1);
    let word = line.text(start..rest.end);
    (word.len() >= 2
        && word.starts_with(':')
        && word.ends_with(':')
        && word.chars().all(|c| c == ':' || is_tag(c)))
    .then_some(start..rest.end)
}
