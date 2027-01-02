// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! What a value holds, and the styles that can spell it.

use crate::Style;
use crate::resolve::resolves;
use thin_rust_byte_search::find_byte_in;

/// A character that only an escape can present, or that no other style keeps: one
/// outside `c-printable` [1], CR and the byte order mark.
const ESCAPED: u8 = 1;
/// A line break of YAML 1.1 that YAML 1.2 takes as text (5.4).
const OLD_BREAK: u8 = 1 << 1;
const TAB: u8 = 1 << 2;
const BREAK: u8 = 1 << 3;
/// A `c-flow-indicator` [23].
const FLOW_INDICATOR: u8 = 1 << 4;
/// A `:` before white space or an end, or a `#` after white space or a start [130].
const INDICATOR: u8 = 1 << 5;
/// White space beside a line break.
const LOOSE_BREAK: u8 = 1 << 6;
/// White space before a line break.
const LOOSE_END: u8 = 1 << 7;

/// Bytes that can add a fact: the controls, DEL, the indicators that matter inside a
/// plain scalar, and the first bytes of the characters that need an escape.
const NOTABLE: [bool; 256] = {
    let mut table = [false; 256];
    let mut at = 0;
    while at < 32 {
        table[at] = true;
        at += 1;
    }
    let others = b":#,[]{}\x7F\xC2\xE2\xEF";
    at = 0;
    while at < others.len() {
        table[others[at] as usize] = true;
        at += 1;
    }
    table
};

/// The place of the first member of a class at `from` or after it.
pub(crate) fn find(bytes: &[u8], from: usize, members: &[bool; 256]) -> Option<usize> {
    let rest = bytes.get(from..)?;
    // A loop is faster than the setup of a search by blocks for a short text.
    let found = if rest.len() < 32 {
        rest.iter().position(|&byte| members[usize::from(byte)])
    } else {
        find_byte_in(rest, members)
    };
    Some(from + found?)
}

/// `s-white` [33].
const WHITE: [u8; 2] = *b" \t";

const fn is_flow_indicator(byte: u8) -> bool {
    matches!(byte, b',' | b'[' | b']' | b'{' | b'}')
}

/// Where a scalar stands.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Place {
    /// Inside a flow collection.
    pub(crate) flow: bool,
    /// The key of a mapping entry.
    pub(crate) key: bool,
    /// The root of a document.
    pub(crate) root: bool,
}

/// One value with the facts that decide its style.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Scalar<'a> {
    pub(crate) text: &'a str,
    facts: u8,
}

impl<'a> Scalar<'a> {
    pub(crate) fn new(text: &'a str) -> Self {
        let bytes = text.as_bytes();
        let mut facts = 0;
        let mut from = 0;
        while let Some(at) = find(bytes, from, &NOTABLE) {
            facts |= fact(bytes, at);
            from = at + 1;
        }
        Self { text, facts }
    }

    const fn has(self, facts: u8) -> bool {
        self.facts & facts != 0
    }

    pub(crate) const fn has_break(self) -> bool {
        self.has(BREAK)
    }

    /// The style for [`Style::Text`].
    pub(crate) fn choose(self, place: Place) -> Style {
        const QUOTED: u8 = ESCAPED | OLD_BREAK;
        let indicator = self.has(FLOW_INDICATOR) && place.flow;
        if !self.has(QUOTED | TAB | BREAK)
            && !indicator
            && !self.text.starts_with("---")
            && !self.text.starts_with("...")
            && self.is_plain(place.flow)
            && !resolves(self.text.as_bytes())
        {
            Style::Plain
        } else if self.has(BREAK)
            && !self.has(QUOTED | TAB | LOOSE_END)
            && !place.flow
            && !self.ends_white()
            && (!place.root || self.first_of_content() != Some(b' '))
        {
            Style::Literal
        } else if self.has(QUOTED | TAB | BREAK) {
            Style::DoubleQuoted
        } else {
            Style::SingleQuoted
        }
    }

    /// Whether a style that the caller named can spell the value.
    pub(crate) fn admits(self, style: Style, place: Place) -> bool {
        match style {
            Style::Plain => {
                // Only a root and a block key can stand at the start of a line.
                let begins_line = place.root || (place.key && !place.flow);
                let marker = begins_line && is_marker(self.text.as_bytes());
                let indicator = place.flow && self.has(FLOW_INDICATOR);
                let refused = self.has(ESCAPED | LOOSE_BREAK) || indicator || marker;
                !refused && self.is_plain(place.flow)
            }
            Style::SingleQuoted => !self.has(ESCAPED | LOOSE_BREAK),
            Style::Literal | Style::Folded => {
                let unmarked = place.root && self.first_of_content() == Some(b' ');
                !(self.has(ESCAPED) || place.flow || unmarked)
            }
            Style::Text | Style::DoubleQuoted => true,
        }
    }

    /// Whether a block scalar gets an indentation indicator [163]. It needs one if its
    /// first line with content begins with a space, which a reader would count as
    /// indentation. It also gets one if it begins with a line break.
    ///
    /// The parent indentation of a root is -1 [207], so the indicator 2 would promise one
    /// space there. That is wrong for a line with content and true without one.
    pub(crate) fn has_indicator(self, root: bool) -> bool {
        match self.text.as_bytes().first() {
            Some(b' ') => true,
            Some(b'\n') => !root || self.first_of_content().is_none(),
            _ => false,
        }
    }

    /// The first byte after the leading line breaks.
    fn first_of_content(self) -> Option<u8> {
        self.text.bytes().find(|&byte| byte != b'\n')
    }

    fn ends_white(self) -> bool {
        self.text
            .bytes()
            .next_back()
            .is_some_and(|byte| WHITE.contains(&byte))
    }

    /// Productions 126 to 133 without the character classes, which the facts cover.
    fn is_plain(self, flow: bool) -> bool {
        let bytes = self.text.as_bytes();
        let Some((&first, rest)) = bytes.split_first() else {
            return false;
        };
        let begins = match first {
            b' ' | b'\t' | b'\n' | b',' | b'[' | b']' | b'{' | b'}' | b'#' | b'&' | b'*' | b'!'
            | b'|' | b'>' | b'\'' | b'"' | b'%' | b'@' | b'`' => false,
            b'-' | b'?' | b':' => rest.first().is_some_and(|&next| {
                !WHITE.contains(&next) && next != b'\n' && !(flow && is_flow_indicator(next))
            }),
            _ => true,
        };
        begins && !self.has(INDICATOR) && !self.ends_white() && bytes.last() != Some(&b'\n')
    }
}

/// The facts of the notable byte at `at`.
fn fact(bytes: &[u8], at: usize) -> u8 {
    let before = at.checked_sub(1).and_then(|at| bytes.get(at)).copied();
    let after = bytes.get(at + 1).copied();
    let third = bytes.get(at + 2).copied();
    let is_edge = |byte: Option<u8>| byte.is_none_or(|byte| WHITE.contains(&byte) || byte == b'\n');
    match bytes[at] {
        b'\t' => TAB,
        b'\n' => {
            let end = before.is_some_and(|byte| WHITE.contains(&byte));
            let start = after.is_some_and(|byte| WHITE.contains(&byte));
            let loose_end = if end { LOOSE_END } else { 0 };
            let loose_break = if end || start { LOOSE_BREAK } else { 0 };
            BREAK | loose_end | loose_break
        }
        b':' if is_edge(after) => INDICATOR,
        b'#' if is_edge(before) => INDICATOR,
        b',' | b'[' | b']' | b'{' | b'}' => FLOW_INDICATOR,
        // U+0080 to U+009F. The next line U+0085 is printable.
        0xC2 => match after {
            Some(0x85) => OLD_BREAK,
            Some(0x80..=0x9F) => ESCAPED,
            _ => 0,
        },
        // U+2028 and U+2029.
        0xE2 if after == Some(0x80) && matches!(third, Some(0xA8 | 0xA9)) => OLD_BREAK,
        // U+FEFF, U+FFFE and U+FFFF.
        0xEF if (after, third) == (Some(0xBB), Some(0xBF))
            || (after == Some(0xBF) && matches!(third, Some(0xBE | 0xBF))) =>
        {
            ESCAPED
        }
        b':' | b'#' | 0xE2 | 0xEF => 0,
        _ => ESCAPED,
    }
}

/// Whether the text would be a document marker at the start of a line [206].
fn is_marker(text: &[u8]) -> bool {
    (text.starts_with(b"---") || text.starts_with(b"..."))
        && text
            .get(3)
            .is_none_or(|&byte| WHITE.contains(&byte) || byte == b'\n')
}
