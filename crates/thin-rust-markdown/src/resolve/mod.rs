// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Resolution of emphasis, strong emphasis, links and images in one run of
//! inline items (one paragraph or heading).
//!
//! This module implements a contract taken from the normative prose of CommonMark
//! 0.31.2: the rules for emphasis and strong emphasis, and those for link text. It
//! is a rewrite from that contract, and `provenance/thin-rust-markdown.json` holds
//! the record of its origin.
//!
//! The caller tokenizes the text into [`Item`]s and calls [`resolve`].
//!
//! # Input
//!
//! An [`Item::Run`] is a whole delimiter run: two adjacent `Run` items of the
//! same character are not well-formed input. Code spans, autolinks, HTML tags
//! and escaped characters are [`Item::Text`], so that they bind more tightly
//! than brackets and emphasis. The `len` of a run is at least 1; a run of
//! length 0 has no effect. The `ch` of a run is `*` or `_`; any other byte is
//! treated as `*`.
//!
//! # Links
//!
//! A `]` pairs with the nearest unpaired `[` or `![` before it. The pair is a
//! link or image if the target lookup returns a [`Found`], and literal
//! otherwise. The lookup is called once for each pair that can still form a
//! link or image, in the order of the closing brackets. A link makes every
//! earlier `[` unable to form a link; earlier `![` openers are unaffected.
//! [`Found::skip`] counts the items after the `]` that spell the destination,
//! title or label. They take no part in resolution and appear nowhere in the
//! output.
//!
//! # Output
//!
//! [`Storage::spans`] lists the formed spans. Spans never cross, and each span
//! is listed before every span that contains it. A [`Span`] names its opening
//! and closing items and the number of characters it takes from each: 1 or 2
//! for [`Kind::Emphasis`] and [`Kind::Strong`], and 1 (the bracket item) for
//! [`Kind::Link`] and [`Kind::Image`].
//!
//! A delimiter run splits, from left to right, into:
//!
//! 1. characters that close spans, in list order (innermost leftmost);
//! 2. literal characters (the run length less all characters taken);
//! 3. characters that open spans, in reverse list order (innermost
//!    rightmost).
//!
//! An [`Item::Open`] that no link or image names as `open` is literal, and so is an
//! [`Item::Close`] that none names as `close`.
//!
//! # Limits
//!
//! [`Limits`] bounds the number of items and the nesting depth of the spans.
//! Memory is linear in the number of items and spans, and so is the running time.
//! The number of spans is at most `items * depth`. No function recurses.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod brackets;
mod emphasis;

use alloc::vec::Vec;
use core::fmt;

use brackets::Link;
use emphasis::Matching;

/// The class of a character next to a delimiter run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Class {
    /// Unicode whitespace, or the start or end of the line.
    Whitespace,
    /// A Unicode punctuation character.
    Punctuation,
    /// Any other character.
    Other,
}

/// One inline item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Item {
    /// Content that is neither a delimiter nor a bracket.
    Text,
    /// An unescaped delimiter run.
    Run {
        /// The delimiter, `b'*'` or `b'_'`.
        ch: u8,
        /// The number of characters in the run.
        len: usize,
        /// The class of the character before the run.
        before: Class,
        /// The class of the character after the run.
        after: Class,
    },
    /// An opening `[`, or `![` when `image` is true.
    Open {
        /// Whether the opener is `![`.
        image: bool,
    },
    /// A `]`.
    Close,
}

/// A successful target lookup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Found<T> {
    /// The caller's target value, returned in the span.
    pub target: T,
    /// The number of items after the `]` that belong to the link syntax. A
    /// number past the end of the input covers all remaining items.
    pub skip: usize,
}

/// What a span is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind<T> {
    /// Emphasis.
    Emphasis,
    /// Strong emphasis.
    Strong,
    /// A link to the target.
    Link(T),
    /// An image with the target.
    Image(T),
}

/// One formed span.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Span<T> {
    /// What the span is.
    pub kind: Kind<T>,
    /// The index of the opening item.
    pub open: usize,
    /// The characters taken from the opening item.
    pub open_len: usize,
    /// The index of the closing item.
    pub close: usize,
    /// The characters taken from the closing item.
    pub close_len: usize,
}

/// The result of [`resolve`] with the storage that one call leaves to the next.
#[derive(Debug)]
pub(crate) struct Storage<T> {
    /// The formed spans, each before every span that contains it.
    pub spans: Vec<Span<T>>,
    /// The brackets that no `]` has ended yet.
    open: Vec<(usize, bool)>,
    links: Vec<Link<T>>,
    matching: Matching,
}

impl<T> Default for Storage<T> {
    fn default() -> Self {
        Self {
            spans: Vec::new(),
            open: Vec::new(),
            links: Vec::new(),
            matching: Matching::default(),
        }
    }
}

impl<T> Storage<T> {
    pub(crate) fn capacity_bytes(&self) -> usize {
        self.spans.capacity() * size_of::<Span<T>>()
            + self.open.capacity() * size_of::<(usize, bool)>()
            + self.links.capacity() * size_of::<Link<T>>()
            + self.matching.capacity_bytes()
    }
}

/// Bounds on one call of [`resolve`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Limits {
    /// The largest accepted number of items, skipped items included.
    pub items: usize,
    /// The largest accepted span nesting depth. A span that contains no span
    /// has depth 1.
    pub depth: usize,
}

/// An input beyond a limit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Error {
    /// The input has more than `limit` items.
    TooManyItems {
        /// The configured limit.
        limit: usize,
    },
    /// The spans nest deeper than `limit`.
    TooDeep {
        /// The configured limit.
        limit: usize,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooManyItems { limit } => write!(f, "more than {limit} inline items"),
            Self::TooDeep { limit } => write!(f, "inline nesting deeper than {limit}"),
        }
    }
}

impl core::error::Error for Error {}

/// Resolves the links, images and emphasis of one run of inline items.
///
/// `target` receives the index of a `]` whose pair can form a link or image.
/// See the module documentation for the output format.
///
/// # Errors
///
/// [`Error::TooManyItems`] before any lookup if `items` is longer than
/// `limits.items`. [`Error::TooDeep`] if the spans would nest deeper than
/// `limits.depth`; lookups have then already run.
pub(crate) fn resolve<T>(
    items: &[Item],
    limits: Limits,
    storage: &mut Storage<T>,
    target: impl FnMut(usize) -> Option<Found<T>>,
) -> Result<(), Error> {
    if items.len() > limits.items {
        return Err(Error::TooManyItems {
            limit: limits.items,
        });
    }
    let Storage {
        spans,
        open,
        links,
        matching,
    } = storage;
    brackets::pair(items, open, links, target);
    emphasis::spans(items, links, limits.depth, matching, spans)
}
