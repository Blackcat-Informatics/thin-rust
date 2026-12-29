// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Autolinks between angle brackets, and those that the autolink extension finds in
//! plain text.

use core::ops::Range;

use thin_rust_byte_search::find_byte;

use crate::blocks::content::{Str, reference, slice};
use crate::classes::{is_alphanumeric, is_space};
use crate::document::{Data, Target};
use crate::html::count;
use crate::inline::{Mark, Scan, What};
use crate::{LinkKind, MarkdownError};

const EMAIL: &str = "mailto:";

/// Reads an autolink that begins with the `<` at `at`. Gives its end and the prefix
/// of its destination.
pub(crate) fn angle(bytes: &[u8], at: usize) -> Option<(usize, &'static str)> {
    uri(bytes, at + 1)
        .map(|end| (end, ""))
        .or_else(|| email(bytes, at + 1).map(|end| (end, EMAIL)))
}

fn uri(bytes: &[u8], at: usize) -> Option<usize> {
    bytes.get(at).filter(|b| b.is_ascii_alphabetic())?;
    let most = bytes.len().min(at + 33);
    let scheme = count(&bytes[at..most], |b| {
        b.is_ascii_alphanumeric() || matches!(b, b'+' | b'.' | b'-')
    });
    if !(2..=32).contains(&scheme) || bytes.get(at + scheme) != Some(&b':') {
        return None;
    }
    let end = at
        + scheme
        + count(&bytes[at + scheme..], |b| {
            !b.is_ascii_control() && !matches!(b, b' ' | b'<' | b'>')
        });
    (bytes.get(end) == Some(&b'>')).then_some(end + 1)
}

fn email(bytes: &[u8], at: usize) -> Option<usize> {
    let local = count(&bytes[at..], |b| {
        b.is_ascii_alphanumeric() || b".!#$%&'*+/=?^_`{|}~-".contains(&b)
    });
    if local == 0 || bytes.get(at + local) != Some(&b'@') {
        return None;
    }
    let mut start = at + local + 1;
    loop {
        let len = count(&bytes[start..], |b| b.is_ascii_alphanumeric() || b == b'-');
        let label = &bytes[start..start + len];
        if !(1..=63).contains(&len) || label[0] == b'-' || label[len - 1] == b'-' {
            return None;
        }
        start += len + 1;
        match bytes.get(start - 1)? {
            b'.' => {}
            b'>' => return Some(start),
            _ => return None,
        }
    }
}

/// A domain in plain text.
struct Domain {
    end: usize,
    /// The start of its last segment but one, if it has two.
    tail: Option<usize>,
}

/// Reads segments of letters, numbers, `-` and `_` with a period between each two.
fn domain(text: &str, at: usize) -> Domain {
    let mut found = Domain {
        end: at,
        tail: None,
    };
    let mut segment = at;
    loop {
        let rest = slice(text, segment..text.len());
        let len = rest
            .find(|c| !is_alphanumeric(c) && !matches!(c, '-' | '_'))
            .unwrap_or(rest.len());
        if len == 0 {
            return found;
        }
        if segment > at {
            // The segment before this one ends at the period.
            let before = slice(text, at..segment - 1);
            found.tail = Some(at + before.rfind('.').map_or(0, |dot| dot + 1));
        }
        found.end = segment + len;
        if text.as_bytes().get(found.end) != Some(&b'.') {
            return found;
        }
        segment = found.end + 1;
    }
}

impl Scan<'_, '_, '_> {
    /// Whether an extended autolink can begin at `at`.
    fn is_boundary(&self, at: usize) -> bool {
        slice(self.text, self.start..at)
            .chars()
            .next_back()
            .is_none_or(|c| is_space(c) || matches!(c, '*' | '_' | '~' | '('))
    }

    /// Reads an extended autolink around the `w` or the `:` at `at`, which begins
    /// with `www.` or a scheme.
    pub(crate) fn extended_autolink(&mut self, at: usize) -> Option<usize> {
        let bytes = self.text.as_bytes();
        let (start, host, prefix) = if bytes[at] == b'w' {
            if !bytes[at..].starts_with(b"www.") {
                return None;
            }
            (at, at + 4, "http://")
        } else {
            if !bytes[at..].starts_with(b"://") {
                return None;
            }
            let before = slice(self.text, self.start..at);
            let scheme = ["https", "http"]
                .into_iter()
                .find(|s| before.ends_with(s))?;
            (at - scheme.len(), at + 3, "")
        };
        if host <= self.bad_domain || !self.is_boundary(start) {
            return None;
        }
        let domain = domain(self.text, host);
        let tail = domain.tail?;
        if slice(self.text, tail..domain.end).contains('_') {
            // Every other domain that begins before its last two segments ends with
            // the same two.
            self.bad_domain = tail;
            return None;
        }
        let end = self.path(start, domain.end);
        let what = What::Autolink {
            kind: LinkKind::ExtendedAutolink,
            prefix,
        };
        Some(self.work.mark(start, end, what))
    }

    /// Gives the end of an extended autolink whose domain ends at `end`.
    fn path(&self, start: usize, end: usize) -> usize {
        let bytes = self.text.as_bytes();
        let mut end = end;
        let mut open = 0;
        // A bracket around the link may still make a link of its own, so the one
        // that closes it is not part of this link.
        let in_bracket = self.work.is_in_bracket();
        while let Some(&byte) = bytes.get(end) {
            match byte {
                b'<' => break,
                _ if is_space(char::from(byte)) => break,
                b'[' => open += 1,
                b']' if open > 0 => open -= 1,
                b']' if in_bracket => break,
                _ => {}
            }
            end += 1;
        }
        self.without_punctuation(start..end)
    }

    /// Leaves out what the extended autolink path validation does not count to a
    /// link.
    fn without_punctuation(&self, link: Range<usize>) -> usize {
        let bytes = &self.text.as_bytes()[..link.end];
        let text = slice(self.text, link.clone());
        let opening = text.matches('(').count();
        let mut closing = text.matches(')').count();
        let mut end = link.end;
        while end > link.start {
            match bytes[end - 1] {
                b'?' | b'!' | b'.' | b',' | b':' | b'*' | b'_' | b'~' => end -= 1,
                b')' if closing > opening => {
                    closing -= 1;
                    end -= 1;
                }
                b';' => {
                    let name = bytes[link.start..end - 1]
                        .iter()
                        .rev()
                        .take_while(|b| b.is_ascii_alphanumeric())
                        .count();
                    let start = end - 1 - name;
                    if name == 0 || start == link.start || bytes[start - 1] != b'&' {
                        break;
                    }
                    end = start - 1;
                }
                _ => break,
            }
        }
        end
    }

    /// Adds an autolink that a mark stands for. Inside another link it is text.
    pub(crate) fn add_autolink(
        &mut self,
        mark: &Mark,
        kind: LinkKind,
        prefix: &str,
    ) -> Result<(), MarkdownError> {
        let live = !self.out.is_in_link();
        let edge = usize::from(kind == LinkKind::Autolink);
        let inner = mark.start + edge..mark.end - edge;
        let source = self.content.range(&(mark.start..mark.end));
        if live {
            let destination = self.content.decoded(
                self.outside,
                inner.clone(),
                prefix,
                false,
                &mut self.out.extra,
            );
            self.open_autolink(source.start, kind, destination)?;
        }
        let mut from = inner.start;
        let text = slice(self.text, 0..inner.end);
        let mut at = from;
        while let Some(step) = find_byte(&text.as_bytes()[at..], b'&') {
            at += step;
            let start = self.out.extra.len();
            if let Some(end) = reference(text, at, self.outside.1, &mut self.out.extra) {
                let decoded = Str::Extra(start, self.out.extra.len());
                self.add_plain(from, from..at)?;
                let source = self.content.range(&(at..end));
                self.out.leaf(source, Data::Text(decoded))?;
                from = end;
                at = end;
            } else {
                at += 1;
            }
        }
        self.add_plain(from, from..inner.end)?;
        if live {
            self.out.close(source.end);
        }
        Ok(())
    }

    fn open_autolink(
        &mut self,
        start: usize,
        kind: LinkKind,
        destination: Str,
    ) -> Result<(), MarkdownError> {
        self.out.targets.push(Target {
            destination,
            title: None,
        });
        let target = self.out.targets.len() - 1;
        self.out.open(start, Data::Link(kind, target))
    }

    /// Adds text in which no other inline is left, with a link for each email
    /// address in it. The source of the text begins with that of `origin`.
    pub(crate) fn add_text(
        &mut self,
        origin: usize,
        range: Range<usize>,
    ) -> Result<(), MarkdownError> {
        let mut origin = origin;
        let mut from = range.start;
        let mut at = from;
        let bytes = &self.text.as_bytes()[..range.end];
        if !self.out.is_in_link() {
            while let Some(step) = find_byte(&bytes[at..], b'@') {
                at += step;
                if let Some((link, prefix)) = self.email(from..range.end, at) {
                    self.add_plain(origin, from..link.start)?;
                    let source = self.content.range(&link);
                    let (outside, extra) = (self.outside, &mut self.out.extra);
                    let destination =
                        self.content
                            .decoded(outside, link.clone(), prefix, false, extra);
                    self.open_autolink(source.start, LinkKind::ExtendedAutolink, destination)?;
                    self.add_plain(link.start, link.clone())?;
                    self.out.close(source.end);
                    from = link.end;
                    origin = from;
                    at = from;
                } else {
                    at += 1;
                }
            }
        }
        self.add_plain(origin, from..range.end)
    }

    /// Reads the email address around the `@` at `at`, with a protocol before it.
    /// Gives the link and the prefix of its destination.
    fn email(&self, range: Range<usize>, at: usize) -> Option<(Range<usize>, &'static str)> {
        let before = slice(self.text, range.start..at);
        let local = before
            .trim_end_matches(|c: char| is_alphanumeric(c) || matches!(c, '.' | '-' | '_' | '+'));
        let text = slice(self.text, 0..range.end);
        let domain = domain(text, at + 1);
        let name = slice(text, at + 1..domain.end);
        if local.len() == before.len() || domain.tail.is_none() || name.ends_with(['-', '_']) {
            return None;
        }
        let mut start = range.start + local.len();
        let mut end = domain.end;
        let mut prefix = EMAIL;
        for protocol in [EMAIL, "xmpp:"] {
            if local.ends_with(protocol) {
                start -= protocol.len();
                prefix = "";
                if protocol != EMAIL && text.as_bytes().get(end) == Some(&b'/') {
                    let resource = slice(text, end + 1..text.len());
                    let len = resource
                        .find(|c| !is_alphanumeric(c) && !matches!(c, '@' | '.'))
                        .unwrap_or(resource.len());
                    let resource = slice(resource, 0..len).trim_end_matches('.');
                    if !resource.is_empty() {
                        end += 1 + resource.len();
                    }
                }
            }
        }
        self.is_boundary(start).then_some((start..end, prefix))
    }
}
