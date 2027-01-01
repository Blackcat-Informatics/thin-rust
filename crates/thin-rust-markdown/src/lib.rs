// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Syntax events for Markdown, each with the bytes of the source that it covers.
//!
//! [`parse`] reads CommonMark 0.31.2 with the five extensions of GitHub Flavored
//! Markdown 0.29: tables, task list items, strikethrough, extended autolinks and
//! the tag filter. [`Document::events`] gives the start and the end of each block
//! and inline and the text between them, in document order.
//!
//! - **Preserved bytes.** Each event comes with a byte range of the source, and the
//!   range of a node holds the ranges of everything inside it. Escapes and
//!   character references are resolved in text, link destinations, titles and info
//!   strings. Autolinks resolve character references only, and `\|` in a table cell
//!   is a pipe in them too. Code spans, code blocks and raw HTML are literal, except
//!   that `\|` in a table cell is a pipe. Line endings and U+0000 are normalized in
//!   all of them. A text borrows from the source where the two are equal.
//! - **Limits.** Every text is a Markdown document, so [`parse`] refuses only what
//!   exceeds [`Limits`]. The caller sets each of them, and none has a default.
//! - **Outside data.** The caller supplies the named character references. Numeric
//!   ones are read here. Link labels match under the full case fold of Unicode
//!   16.0.0: the rows with status C or F in the [`CaseFolding.txt`] of that release,
//!   whose SHA-256 digest is
//!   `6f1f9c588eb4a5c718d9e8f93b782685e5c7fec872cf05e8e6878053599e09bb`.
//! - **Writing.** The crate writes neither HTML nor Markdown. [`filtered_tags`]
//!   finds what the tag filter replaces in raw HTML.
//!
//! [`CaseFolding.txt`]: https://www.unicode.org/Public/16.0.0/ucd/CaseFolding.txt
//!
//! The crate links `core` and `alloc` only, and its call depth does not follow the
//! nesting of the input.

#![forbid(unsafe_code)]
#![no_std]

extern crate alloc;
#[cfg(test)]
extern crate std;

mod autolink;
mod blocks;
mod classes;
mod document;
mod emit;
mod error;
mod folds;
mod html;
mod inline;
mod link;
mod nodes;
mod resolve;

pub use document::{Alignment, Document, Event, Events, LinkKind, Tag};
pub use emit::Scratch;
pub use error::MarkdownError;
pub use html::filtered_tags;

/// The sizes that [`parse`] accepts. No limit has a default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// The most bytes in the source.
    pub length: usize,
    /// The most nodes that are open at once, which is the most [`Event::Start`]
    /// without their [`Event::End`]. Blocks and inlines count alike.
    pub depth: usize,
    /// The most link reference definitions, repeated ones included.
    pub definitions: usize,
    /// The most nodes. A node is one event, or one pair of start and end. The cells
    /// that fill up the short rows of a table are nodes that no source byte pays for.
    pub nodes: usize,
}

/// Reads a document.
///
/// `reference` gives the text of a named character reference from its name without
/// the `&` and the `;`, such as `amp`, or nothing for an unknown name, which is then
/// plain text. CommonMark takes the names from the list of HTML5.
///
/// ```
/// use thin_rust_markdown::{Event, Limits, parse};
///
/// let limits = Limits { length: 1024, depth: 16, definitions: 16, nodes: 256 };
/// let document = parse("AT&amp;T", limits, |name| (name == "amp").then_some("&"))?;
/// let text: String = document
///     .events()
///     .filter_map(|(event, _)| match event {
///         Event::Text(text) => Some(text),
///         _ => None,
///     })
///     .collect();
/// assert_eq!(text, "AT&T");
/// # Ok::<(), thin_rust_markdown::MarkdownError>(())
/// ```
///
/// # Errors
/// Refuses a source that exceeds one of `limits`.
pub fn parse<S: AsRef<str>>(
    source: &str,
    limits: Limits,
    reference: impl Fn(&str) -> Option<S>,
) -> Result<Document<'_>, MarkdownError> {
    parse_in(source, limits, reference, &mut Scratch::new())
}

/// Reads a document as [`parse`] does, with the working storage in `scratch`.
///
/// The document has its own storage, so it stays valid when `scratch` serves another
/// one. After a refusal `scratch` can be used again as after a document.
///
/// ```
/// use thin_rust_markdown::{Limits, Scratch, parse_in};
///
/// let limits = Limits { length: 1024, depth: 16, definitions: 16, nodes: 256 };
/// let mut scratch = Scratch::new();
/// let mut events = 0;
/// for note in ["# One", "- two\n- three", "*four*"] {
///     let document = parse_in(note, limits, |_| None::<&str>, &mut scratch)?;
///     events += document.events().count();
/// }
/// assert_eq!(events, 20);
/// # Ok::<(), thin_rust_markdown::MarkdownError>(())
/// ```
///
/// # Errors
/// Refuses a source that exceeds one of `limits`.
pub fn parse_in<'a, S: AsRef<str>>(
    source: &'a str,
    limits: Limits,
    reference: impl Fn(&str) -> Option<S>,
    scratch: &mut Scratch,
) -> Result<Document<'a>, MarkdownError> {
    let names = |name: &str, out: &mut alloc::string::String| {
        reference(name)
            .map(|text| out.push_str(text.as_ref()))
            .is_some()
    };
    emit::document(source, limits, &names, scratch)
}
