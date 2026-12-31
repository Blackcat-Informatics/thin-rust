// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Recognition of leaf block starts and ends.

use core::ops::Range;

use super::content::{slice, tail};
use super::lines::is_space_or_tab;

/// Level of an ATX heading and the range of its content in `text`, which
/// starts at the first `#`.
pub(crate) fn atx_heading(text: &str) -> Option<(u8, Range<usize>)> {
    let level = text.bytes().take(7).take_while(|&b| b == b'#').count();
    let rest = tail(text, level);
    if !(1..=6).contains(&level) || !(rest.is_empty() || rest.starts_with(is_space_or_tab)) {
        return None;
    }
    let content = rest.trim_end_matches(is_space_or_tab);
    let open = content.trim_end_matches('#');
    // A closing sequence follows a space or tab, which `rest` begins with.
    let content = if open.ends_with(is_space_or_tab) {
        open.trim_end_matches(is_space_or_tab)
    } else {
        content
    };
    let end = level + content.len();
    let start = text.len() - rest.trim_start_matches(is_space_or_tab).len();
    Some((u8::try_from(level).ok()?, start.min(end)..end))
}

/// Level of a setext underline; `text` starts after the indentation.
pub(crate) fn setext_underline(text: &str) -> Option<u8> {
    let line = text.trim_end_matches(is_space_or_tab);
    let first = line.chars().next()?;
    let level = match first {
        '=' => 1,
        '-' => 2,
        _ => return None,
    };
    line.chars().all(|c| c == first).then_some(level)
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Fence {
    marker: char,
    length: usize,
    /// Columns removed from each content line.
    pub(crate) indent: usize,
}

/// An opening fence and the range of its info string in `text`.
pub(crate) fn opening_fence(text: &str, indent: usize) -> Option<(Fence, Range<usize>)> {
    let marker = text.chars().next().filter(|&c| c == '`' || c == '~')?;
    let rest = text.trim_start_matches(marker);
    let length = text.len() - rest.len();
    if length < 3 || (marker == '`' && rest.contains('`')) {
        return None;
    }
    let fence = Fence {
        marker,
        length,
        indent,
    };
    let start = text.len() - rest.trim_start_matches(is_space_or_tab).len();
    let end = text.trim_end_matches(is_space_or_tab).len();
    Some((fence, start.min(end)..end))
}

pub(crate) fn closes_fence(fence: Fence, text: &str) -> bool {
    let rest = text.trim_start_matches(fence.marker);
    text.len() - rest.len() >= fence.length && rest.chars().all(is_space_or_tab)
}

/// Start condition number of an HTML block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct HtmlKind(u8);

impl HtmlKind {
    /// Types 6 and 7 end before a blank line.
    pub(crate) fn ends_at_blank(self) -> bool {
        self.0 >= 6
    }

    pub(crate) fn can_interrupt_paragraph(self) -> bool {
        self.0 != 7
    }

    /// Whether `line` meets the end condition of types 1 to 5.
    pub(crate) fn ends_on(self, line: &str) -> bool {
        match self.0 {
            1 => line.match_indices("</").any(|(i, _)| {
                LITERAL_TAGS.iter().any(|name| {
                    let after = &line.as_bytes()[i + 2..];
                    starts_ignoring_case(after, name) && after.get(name.len()) == Some(&b'>')
                })
            }),
            2 => line.contains("-->"),
            3 => line.contains("?>"),
            4 => line.contains('>'),
            5 => line.contains("]]>"),
            _ => false,
        }
    }
}

const LITERAL_TAGS: [&str; 4] = ["pre", "script", "style", "textarea"];

const BLOCK_TAGS: [&str; 62] = [
    "address",
    "article",
    "aside",
    "base",
    "basefont",
    "blockquote",
    "body",
    "caption",
    "center",
    "col",
    "colgroup",
    "dd",
    "details",
    "dialog",
    "dir",
    "div",
    "dl",
    "dt",
    "fieldset",
    "figcaption",
    "figure",
    "footer",
    "form",
    "frame",
    "frameset",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "head",
    "header",
    "hr",
    "html",
    "iframe",
    "legend",
    "li",
    "link",
    "main",
    "menu",
    "menuitem",
    "nav",
    "noframes",
    "ol",
    "optgroup",
    "option",
    "p",
    "param",
    "search",
    "section",
    "summary",
    "table",
    "tbody",
    "td",
    "tfoot",
    "th",
    "thead",
    "title",
    "tr",
    "track",
    "ul",
];

fn starts_ignoring_case(bytes: &[u8], prefix: &str) -> bool {
    bytes
        .get(..prefix.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(prefix.as_bytes()))
}

/// The HTML start condition that `text`, after the indentation, meets.
pub(crate) fn html_start(text: &str) -> Option<HtmlKind> {
    let bytes = text.strip_prefix('<')?.as_bytes();
    let name_len = bytes
        .iter()
        .take_while(|b| b.is_ascii_alphanumeric())
        .count();
    let literal = LITERAL_TAGS
        .iter()
        .any(|n| bytes[..name_len].eq_ignore_ascii_case(n.as_bytes()));
    if literal && matches!(bytes.get(name_len), None | Some(b' ' | b'\t' | b'>')) {
        return Some(HtmlKind(1));
    }
    if text.starts_with("<!--") {
        return Some(HtmlKind(2));
    }
    if text.starts_with("<?") {
        return Some(HtmlKind(3));
    }
    if bytes.first() == Some(&b'!') && bytes.get(1).is_some_and(u8::is_ascii_alphabetic) {
        return Some(HtmlKind(4));
    }
    if text.starts_with("<![CDATA[") {
        return Some(HtmlKind(5));
    }
    if block_tag(bytes) {
        return Some(HtmlKind(6));
    }
    complete_tag(text).then_some(HtmlKind(7))
}

/// Condition 6; `bytes` follows the `<`.
fn block_tag(bytes: &[u8]) -> bool {
    let bytes = bytes.strip_prefix(b"/").unwrap_or(bytes);
    let len = bytes
        .iter()
        .take_while(|b| b.is_ascii_alphanumeric())
        .count();
    let (name, after) = bytes.split_at(len);
    BLOCK_TAGS
        .iter()
        .any(|n| name.eq_ignore_ascii_case(n.as_bytes()))
        && (matches!(after.first(), None | Some(b' ' | b'\t' | b'>')) || after.starts_with(b"/>"))
}

/// Condition 7: one complete tag and then only spaces and tabs.
fn complete_tag(text: &str) -> bool {
    let rest = match text.strip_prefix("</") {
        Some(rest) => closing_tag(rest),
        None => text.strip_prefix('<').and_then(open_tag),
    };
    rest.is_some_and(|rest| rest.chars().all(is_space_or_tab))
}

fn tag_name(text: &str) -> Option<(&str, &str)> {
    if !text.starts_with(|c: char| c.is_ascii_alphabetic()) {
        return None;
    }
    let end = text
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
        .unwrap_or(text.len());
    Some((slice(text, 0..end), tail(text, end)))
}

fn closing_tag(text: &str) -> Option<&str> {
    let (_, rest) = tag_name(text)?;
    rest.trim_start_matches(is_space_or_tab).strip_prefix('>')
}

fn open_tag(text: &str) -> Option<&str> {
    let (name, mut rest) = tag_name(text)?;
    if LITERAL_TAGS.iter().any(|n| name.eq_ignore_ascii_case(n)) {
        return None;
    }
    loop {
        let trimmed = rest.trim_start_matches(is_space_or_tab);
        if let Some(after) = trimmed
            .strip_prefix('>')
            .or_else(|| trimmed.strip_prefix("/>"))
        {
            return Some(after);
        }
        // An attribute needs space before its name.
        if trimmed.len() == rest.len() {
            return None;
        }
        rest = attribute(trimmed)?;
    }
}

fn attribute(text: &str) -> Option<&str> {
    let name_start = |c: char| c.is_ascii_alphabetic() || c == '_' || c == ':';
    if !text.starts_with(name_start) {
        return None;
    }
    let rest =
        text.trim_start_matches(|c: char| name_start(c) || c.is_ascii_digit() || ".-".contains(c));
    let Some(value) = rest.trim_start_matches(is_space_or_tab).strip_prefix('=') else {
        return Some(rest);
    };
    let value = value.trim_start_matches(is_space_or_tab);
    if let quote @ ('"' | '\'') = value.chars().next()? {
        return tail(value, 1).split_once(quote).map(|(_, after)| after);
    }
    let end = value
        .find(|c: char| " \t\"'=<>`".contains(c))
        .unwrap_or(value.len());
    (end > 0).then(|| tail(value, end))
}
