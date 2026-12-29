// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Raw HTML in text: complete tags, and the tag filter.

use alloc::collections::BTreeSet;

use thin_rust_byte_search::find_byte;

use crate::blocks::content::slice;
use crate::blocks::definitions::skip_break;

/// What earlier scans of one text did not find, so that no scan repeats their work.
#[derive(Debug, Default)]
pub(crate) struct Missing {
    /// Whether `-->`, `?>`, `]]>` and `>` are known to be missing from here on.
    ends: [bool; 4],
    /// The opening quotes of attribute values that a scan has passed. A second scan
    /// that comes to one follows a tag that failed after it, and fails as well.
    quotes: BTreeSet<usize>,
}

const ENDS: [&str; 4] = ["-->", "?>", "]]>", ">"];

impl Missing {
    pub(crate) fn clear(&mut self) {
        self.ends = [false; 4];
        self.quotes.clear();
    }

    /// Finds the end after the next `ENDS[which]`.
    fn after(&mut self, text: &str, from: usize, which: usize) -> Option<usize> {
        if self.ends[which] {
            return None;
        }
        let found = slice(text, from..text.len()).find(ENDS[which]);
        self.ends[which] = found.is_none();
        found.map(|step| from + step + ENDS[which].len())
    }
}

/// Reads one HTML tag of CommonMark that begins with the `<` at `at` and gives its
/// end.
pub(crate) fn tag(text: &str, at: usize, missing: &mut Missing) -> Option<usize> {
    let bytes = text.as_bytes();
    match bytes[at + 1..] {
        // `<!-->` and `<!--->` are comments, so the end may share the hyphens.
        [b'!', b'-', b'-', ..] => missing.after(text, at + 2, 0),
        [b'?', ..] => missing.after(text, at + 2, 1),
        [b'!', b'[', b'C', b'D', b'A', b'T', b'A', b'[', ..] => missing.after(text, at + 9, 2),
        [b'!', letter, ..] if letter.is_ascii_alphabetic() => missing.after(text, at + 3, 3),
        [b'/', ..] => {
            let end = skip_break(text, tag_name(bytes, at + 2)?);
            (bytes.get(end) == Some(&b'>')).then_some(end + 1)
        }
        _ => open_tag(text, at, missing),
    }
}

fn open_tag(text: &str, at: usize, missing: &mut Missing) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut end = tag_name(bytes, at + 1)?;
    loop {
        let next = skip_break(text, end);
        match bytes[next..] {
            [b'>', ..] => return Some(next + 1),
            [b'/', b'>', ..] => return Some(next + 2),
            [first, ..]
                if next > end && (first.is_ascii_alphabetic() || matches!(first, b'_' | b':')) => {}
            _ => return None,
        }
        end = next
            + count(&bytes[next..], |b| {
                b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b':' | b'-')
            });
        let equals = skip_break(text, end);
        if bytes.get(equals) == Some(&b'=') {
            end = value(bytes, skip_break(text, equals + 1), missing)?;
        }
    }
}

/// Reads an attribute value.
fn value(bytes: &[u8], at: usize, missing: &mut Missing) -> Option<usize> {
    let quote = *bytes.get(at)?;
    if matches!(quote, b'"' | b'\'') {
        if !missing.quotes.insert(at) {
            return None;
        }
        return find_byte(&bytes[at + 1..], quote).map(|step| at + step + 2);
    }
    let len = count(&bytes[at..], |b| {
        !matches!(
            b,
            b' ' | b'\t' | b'\n' | b'"' | b'\'' | b'=' | b'<' | b'>' | b'`'
        )
    });
    (len > 0).then_some(at + len)
}

fn tag_name(bytes: &[u8], at: usize) -> Option<usize> {
    bytes.get(at).filter(|b| b.is_ascii_alphabetic())?;
    Some(
        at + count(&bytes[at..], |b| {
            b.is_ascii_alphanumeric() || matches!(b, b'-')
        }),
    )
}

/// How many bytes at the start belong to a class.
pub(crate) fn count(bytes: &[u8], class: impl Fn(u8) -> bool) -> usize {
    bytes.iter().take_while(|&&b| class(b)).count()
}

/// The elements that the tag filter names.
const FILTERED: [&str; 9] = [
    "title",
    "textarea",
    "style",
    "xmp",
    "iframe",
    "noembed",
    "noframes",
    "script",
    "plaintext",
];

fn is_one_of(names: &[&str], name: &str) -> bool {
    names.iter().any(|known| known.eq_ignore_ascii_case(name))
}

/// Finds the tags in raw HTML that the tag filter of GitHub Flavored Markdown
/// disallows, and gives the offset of the `<` of each.
///
/// `html` is the text of an [`Event::Html`](crate::Event::Html). A writer of HTML
/// that applies the filter writes `&lt;` at each offset. The filter names `title`,
/// `textarea`, `style`, `xmp`, `iframe`, `noembed`, `noframes`, `script` and
/// `plaintext` in any letter case, and their end tags count as well.
///
/// ```
/// use thin_rust_markdown::filtered_tags;
///
/// let found: Vec<usize> = filtered_tags("<b><XMP>a</xmp><titles>").collect();
/// assert_eq!(found, [3, 9]);
/// ```
pub fn filtered_tags(html: &str) -> impl Iterator<Item = usize> {
    html.match_indices('<').filter_map(|(at, _)| {
        let bytes = html.as_bytes();
        let start = at + 1 + usize::from(bytes.get(at + 1) == Some(&b'/'));
        let end = tag_name(bytes, start)?;
        let ended = matches!(
            bytes[end..],
            [] | [b' ' | b'\t' | b'\n' | b'\x0c' | b'\r' | b'/' | b'>', ..]
        );
        (ended && is_one_of(&FILTERED, slice(html, start..end))).then_some(at)
    })
}
