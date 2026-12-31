// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The inlines of one leaf block.
//!
//! One scan notes a [`Mark`] for everything that is not plain text, in the order of
//! the text. [`resolve`] then finds the links, the images and the emphasis that the
//! marks form, and strikethrough takes its place among them. The marks become nodes,
//! and what lies between them is text.

use alloc::string::String;
use alloc::vec::Vec;
use core::cmp::Reverse;
use core::ops::Range;

use thin_rust_byte_search::find_byte_in;

use crate::blocks::content::{Content, Names, Str, is_escape, reference, slice};
use crate::blocks::definitions::label;
use crate::blocks::labels::{Labels, normalize};
use crate::classes::{is_punctuation, is_whitespace};
use crate::document::{Data, Target};
use crate::html::{self, Missing, count};
use crate::link;
use crate::resolve::{self, Class, Found, Item, Kind, resolve};
use crate::{Document, LinkKind, MarkdownError};

/// The bytes at which the scan stops. A `w` can begin `www.`, and a colon can stand
/// after a scheme.
const STOPS: [bool; 256] = {
    let mut stops = [false; 256];
    let bytes = b"\n\\`*_~[]!<&w:";
    let mut at = 0;
    while at < bytes.len() {
        stops[bytes[at] as usize] = true;
        at += 1;
    }
    stops
};

/// Something in the text that is not plain text.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Mark {
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) what: What,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum What {
    /// The backslash before an escaped character, which is text.
    Escape,
    Reference(Str),
    Code,
    Html,
    Break {
        hard: bool,
    },
    /// A delimiter run, with the classes of the characters around it.
    Run {
        delimiter: u8,
        before: Class,
        after: Class,
    },
    /// The `[` or `![` that can begin a link or an image.
    Open {
        image: bool,
    },
    /// The `]` that ends the innermost bracket. With a target, which has an index,
    /// the mark covers the rest of the link too.
    Close(Option<(LinkKind, usize)>),
    /// An autolink. The prefix completes its destination.
    Autolink {
        kind: LinkKind,
        prefix: &'static str,
    },
}

impl Mark {
    /// What the resolver sees of this mark. The contract of emphasis does not know
    /// the tilde, so its runs are text there.
    const fn item(&self) -> Item {
        match self.what {
            What::Run {
                delimiter: ch @ (b'*' | b'_'),
                before,
                after,
            } => Item::Run {
                ch,
                len: self.end - self.start,
                before,
                after,
            },
            What::Open { image } => Item::Open { image },
            What::Close(_) => Item::Close,
            _ => Item::Text,
        }
    }
}

/// A node that two marks form.
#[derive(Clone, Copy, Debug)]
struct Span {
    data: Data,
    open: usize,
    close: usize,
    /// How many characters of a delimiter run it takes on each side. A bracket is
    /// taken whole.
    width: usize,
}

/// A bracket whose end the scan has not found.
#[derive(Clone, Copy, Debug)]
struct Bracket {
    /// Where its text begins.
    text: usize,
    image: bool,
    /// How many links the scan had found before it.
    links: usize,
}

/// The storage that the leaf blocks share.
#[derive(Debug, Default)]
pub(crate) struct Inlines {
    marks: Vec<Mark>,
    items: Vec<Item>,
    /// The nodes that the marks form, by their last mark and from the inside out.
    spans: Vec<Span>,
    /// The indices of `spans`, by the first mark and from the outside in.
    openings: Vec<usize>,
    brackets: Vec<Bracket>,
    /// Every backtick string as its length and its start, in ascending order.
    backticks: Vec<(usize, usize)>,
    missing: Missing,
    /// The matching form of a label.
    key: String,
    resolution: resolve::Storage<(LinkKind, usize)>,
    strike: Strike,
}

/// The storage of [`strike`].
#[derive(Debug, Default)]
struct Strike {
    starts: Vec<usize>,
    /// The first marks of the spans around the current mark.
    around: Vec<usize>,
    /// The runs of one tilde and of two that can still begin a span.
    waiting: [Vec<usize>; 2],
}

impl Inlines {
    pub(crate) fn capacity_bytes(&self) -> usize {
        let Strike {
            starts,
            around,
            waiting: [one, two],
        } = &self.strike;
        let indices = [&self.openings, starts, around, one, two];
        indices.map(Vec::capacity).iter().sum::<usize>() * size_of::<usize>()
            + self.marks.capacity() * size_of::<Mark>()
            + self.items.capacity() * size_of::<Item>()
            + self.spans.capacity() * size_of::<Span>()
            + self.brackets.capacity() * size_of::<Bracket>()
            + self.backticks.capacity() * size_of::<(usize, usize)>()
            + self.key.capacity()
            + self.resolution.capacity_bytes()
    }

    /// Adds the inlines of a text from `start` on.
    pub(crate) fn read(
        &mut self,
        content: &Content,
        start: usize,
        (source, names): (&str, Names<'_>),
        labels: &Labels,
        out: &mut Document<'_>,
    ) -> Result<(), MarkdownError> {
        self.marks.clear();
        self.brackets.clear();
        self.backticks.clear();
        let mut scan = Scan {
            text: content.text(source),
            start,
            content,
            outside: (source, names),
            labels,
            work: self,
            out,
            links: 0,
            bad_domain: 0,
        };
        scan.run();
        // A set gives its storage back when it is emptied, so none is left between texts.
        scan.work.missing.clear();
        scan.resolve()?;
        scan.emit()
    }

    /// Adds a mark and gives its end.
    pub(crate) fn mark(&mut self, start: usize, end: usize, what: What) -> usize {
        self.marks.push(Mark { start, end, what });
        end
    }

    /// Whether the scan is inside a bracket that can still begin a link.
    pub(crate) const fn is_in_bracket(&self) -> bool {
        !self.brackets.is_empty()
    }
}

/// The work on one text.
pub(crate) struct Scan<'t, 'w, 'a> {
    pub(crate) text: &'t str,
    /// Where the inlines begin.
    pub(crate) start: usize,
    pub(crate) content: &'t Content,
    pub(crate) outside: (&'t str, Names<'t>),
    labels: &'t Labels,
    pub(crate) work: &'w mut Inlines,
    pub(crate) out: &'w mut Document<'a>,
    /// How many links end before the scan. Images do not count.
    links: usize,
    /// The domains that begin up to here in one stretch of text are not valid.
    pub(crate) bad_domain: usize,
}

impl Scan<'_, '_, '_> {
    fn run(&mut self) {
        let bytes = self.text.as_bytes();
        let mut from = self.start;
        while let Some(step) = find_byte_in(&bytes[from..], &STOPS) {
            let at = from + step;
            from = match bytes[at] {
                b'\n' => self.line_break(at),
                b'\\' if bytes.get(at + 1) == Some(&b'\n') => {
                    self.work.mark(at, at + 2, What::Break { hard: true })
                }
                b'\\' if is_escape(bytes, at) => self.work.mark(at, at + 1, What::Escape) + 1,
                b'`' => self.code(at),
                b'*' | b'_' | b'~' => self.delimiters(at),
                b'[' => self.bracket(at, at + 1),
                b'!' if bytes.get(at + 1) == Some(&b'[') => self.bracket(at, at + 2),
                b']' => self.close_bracket(at),
                b'<' => self.angle(at),
                b'&' => self.reference(at),
                b'w' | b':' => self.extended_autolink(at).unwrap_or(at + 1),
                _ => at + 1,
            };
        }
    }

    /// Notes a line ending with the spaces before it.
    fn line_break(&mut self, at: usize) -> usize {
        let from = self.work.marks.last().map_or(self.start, |mark| mark.end);
        let before = slice(self.text, from..at);
        let text = before.trim_end_matches(' ').len();
        let hard = before.len() - text >= 2;
        self.work.mark(from + text, at + 1, What::Break { hard })
    }

    fn code(&mut self, at: usize) -> usize {
        let bytes = self.text.as_bytes();
        if self.work.backticks.is_empty() {
            let mut from = at;
            while let Some(step) = thin_rust_byte_search::find_byte(&bytes[from..], b'`') {
                let start = from + step;
                let len = count(&bytes[start..], |b| b == b'`');
                self.work.backticks.push((len, start));
                from = start + len;
            }
            self.work.backticks.sort_unstable();
        }
        let len = count(&bytes[at..], |b| b == b'`');
        let backticks = &self.work.backticks;
        let next = backticks.partition_point(|&string| string < (len, at + len));
        match backticks.get(next) {
            Some(&(found, end)) if found == len => self.work.mark(at, end + len, What::Code),
            _ => at + len,
        }
    }

    fn delimiters(&mut self, at: usize) -> usize {
        let delimiter = self.text.as_bytes()[at];
        let len = count(&self.text.as_bytes()[at..], |b| b == delimiter);
        let end = at + len;
        if delimiter == b'~' && len > 2 {
            return end;
        }
        let before = slice(self.text, 0..at).chars().next_back().unwrap_or(' ');
        let after = slice(self.text, end..self.text.len())
            .chars()
            .next()
            .unwrap_or(' ');
        let what = What::Run {
            delimiter,
            before: class(before),
            after: class(after),
        };
        self.work.mark(at, end, what)
    }

    fn bracket(&mut self, at: usize, end: usize) -> usize {
        let image = end - at == 2;
        self.work.brackets.push(Bracket {
            text: end,
            image,
            links: self.links,
        });
        self.work.mark(at, end, What::Open { image })
    }

    fn angle(&mut self, at: usize) -> usize {
        if let Some((end, prefix)) = crate::autolink::angle(self.text.as_bytes(), at) {
            self.links += 1;
            let what = What::Autolink {
                kind: LinkKind::Autolink,
                prefix,
            };
            return self.work.mark(at, end, what);
        }
        match html::tag(self.text, at, &mut self.work.missing) {
            Some(end) => self.work.mark(at, end, What::Html),
            None => at + 1,
        }
    }

    fn reference(&mut self, at: usize) -> usize {
        let start = self.out.extra.len();
        match reference(self.text, at, self.outside.1, &mut self.out.extra) {
            Some(end) => {
                let text = Str::Extra(start, self.out.extra.len());
                self.work.mark(at, end, What::Reference(text))
            }
            None => at + 1,
        }
    }

    /// Ends the innermost bracket. What follows the `]` of a link is not read as
    /// inlines, so the scan looks for the target here. A bracket with a link inside it
    /// is no link itself.
    fn close_bracket(&mut self, at: usize) -> usize {
        let Some(bracket) = self.work.brackets.pop() else {
            return at + 1;
        };
        let found = if bracket.image || bracket.links == self.links {
            self.target(bracket.text, at)
        } else {
            None
        };
        let Some((kind, target, end)) = found else {
            return self.work.mark(at, at + 1, What::Close(None));
        };
        self.links += usize::from(!bracket.image);
        self.work.mark(at, end, What::Close(Some((kind, target))))
    }

    /// Finds the target of a link whose text ends with the `]` at `close`.
    fn target(&mut self, open: usize, close: usize) -> Option<(LinkKind, usize, usize)> {
        let bytes = self.text.as_bytes();
        let after = close + 1;
        if bytes.get(after) == Some(&b'(')
            && let Some(parts) = link::inline(self.text, after)
        {
            let end = parts.end;
            let target = Target::read(self.content, self.outside, parts, &mut self.out.extra);
            self.out.targets.push(target);
            return Some((LinkKind::Inline, self.out.targets.len() - 1, end));
        }
        if self.labels.is_empty() {
            return None;
        }
        if bytes.get(after) == Some(&b'[')
            && let Some(label) = label(self.text, after)
        {
            let end = label.end + 1;
            let target = self.labelled(label)?;
            return Some((LinkKind::Full, target, end));
        }
        // The text is the label, if it is one.
        let label = label(self.text, open - 1).filter(|label| label.end == close)?;
        let target = self.labelled(label)?;
        Some(if bytes[after..].starts_with(b"[]") {
            (LinkKind::Collapsed, target, after + 2)
        } else {
            (LinkKind::Shortcut, target, after)
        })
    }

    /// The target of a label. The targets of the definitions come first, in the same
    /// order.
    fn labelled(&mut self, label: Range<usize>) -> Option<usize> {
        self.work.key.clear();
        normalize(slice(self.text, label), &mut self.work.key);
        self.labels.get(&self.work.key)
    }

    /// Finds the nodes that the marks form.
    fn resolve(&mut self) -> Result<(), MarkdownError> {
        let Inlines {
            marks,
            items,
            spans,
            openings,
            resolution,
            strike: storage,
            ..
        } = &mut *self.work;
        items.clear();
        items.extend(marks.iter().map(Mark::item));
        // Every item has a byte of the source to itself. The document checks the depth
        // when it opens a node, where it knows the blocks around it and the offset.
        let limits = resolve::Limits {
            items: self.out.limits.length,
            depth: usize::MAX,
        };
        resolve(items, limits, resolution, |close| match marks[close].what {
            What::Close(Some(target)) => Some(Found { target, skip: 0 }),
            _ => None,
        })
        .map_err(|refusal| match refusal {
            resolve::Error::TooManyItems { limit } => MarkdownError::InputTooLong {
                length: items.len(),
                limit,
            },
            resolve::Error::TooDeep { limit } => MarkdownError::TooDeep {
                offset: self.content.range(&(self.start..self.start)).start,
                limit,
            },
        })?;
        spans.clear();
        spans.extend(resolution.spans.drain(..).map(|span| Span {
            data: match span.kind {
                Kind::Emphasis => Data::Emphasis,
                Kind::Strong => Data::Strong,
                Kind::Link((kind, target)) => Data::Link(kind, target),
                Kind::Image((kind, target)) => Data::Image(kind, target),
            },
            open: span.open,
            close: span.close,
            width: span.open_len,
        }));
        let is_tilde = |mark: &Mark| {
            matches!(
                mark.what,
                What::Run {
                    delimiter: b'~',
                    ..
                }
            )
        };
        if marks.iter().any(is_tilde) {
            strike(marks, spans, storage);
        }
        openings.clear();
        openings.extend(0..spans.len());
        openings.sort_unstable_by_key(|&span| (spans[span].open, Reverse(span)));
        Ok(())
    }

    /// Adds the nodes.
    fn emit(&mut self) -> Result<(), MarkdownError> {
        // The text that is not added yet, and where its source begins.
        let mut from = self.start;
        let mut origin = from;
        // The spans and the openings that are used.
        let mut next_span = 0;
        let mut next_opening = 0;
        for index in 0..self.work.marks.len() {
            let mark = self.work.marks[index];
            if let What::Run { .. } | What::Open { .. } | What::Close(_) = mark.what {
                let Inlines {
                    spans, openings, ..
                } = &*self.work;
                let closes = run_from(spans, next_span, |span| span.close == index);
                let opens = run_from(openings, next_opening, |&span| spans[span].open == index);
                if closes.is_empty() && opens.is_empty() {
                    continue;
                }
                (next_span, next_opening) = (closes.end, opens.end);
                self.add_text(origin, from..mark.start)?;
                from = self.add_edges(&mark, closes, opens)?;
                origin = from;
                continue;
            }
            self.add_text(origin, from..mark.start)?;
            from = mark.end;
            origin = from;
            let source = self.content.range(&(mark.start..mark.end));
            match mark.what {
                // The backslash belongs to the text after it.
                What::Escape => origin = mark.start,
                What::Reference(text) => self.out.leaf(source, Data::Text(text))?,
                What::Code => {
                    let text = self.code_text(&mark);
                    self.out.leaf(source, Data::Code(text))?;
                }
                What::Html => {
                    let text = self.content.part(
                        self.outside.0,
                        mark.start..mark.end,
                        &mut self.out.extra,
                    );
                    self.out.leaf(source, Data::Html(text))?;
                }
                What::Break { hard } => self.out.leaf(source, Data::Break(hard))?,
                What::Autolink { kind, prefix } => self.add_autolink(&mark, kind, prefix)?,
                What::Run { .. } | What::Open { .. } | What::Close(_) => {}
            }
        }
        self.add_text(origin, from..self.text.len())
    }

    /// Adds the ends and then the starts of nodes at a mark, with the text between
    /// them. Gives where the text after the last end begins, or the end of the mark.
    fn add_edges(
        &mut self,
        mark: &Mark,
        closes: Range<usize>,
        opens: Range<usize>,
    ) -> Result<usize, MarkdownError> {
        let is_run = matches!(mark.what, What::Run { .. });
        let width = |span: &Span| {
            if is_run {
                span.width
            } else {
                mark.end - mark.start
            }
        };
        let mut at = mark.start;
        for span in closes {
            let end = at + width(&self.work.spans[span]);
            self.out.close(self.content.range(&(at..end)).end);
            at = end;
        }
        if opens.is_empty() {
            return Ok(at);
        }
        let taken: usize = self.work.openings[opens.clone()]
            .iter()
            .map(|&span| width(&self.work.spans[span]))
            .sum();
        self.add_text(at, at..mark.end - taken)?;
        at = mark.end - taken;
        for opening in opens {
            let span = self.work.spans[self.work.openings[opening]];
            let end = at + width(&span);
            self.out
                .open(self.content.range(&(at..end)).start, span.data)?;
            at = end;
        }
        Ok(at)
    }

    /// Normalizes the text of a code span.
    fn code_text(&mut self, mark: &Mark) -> Str {
        let bytes = self.text.as_bytes();
        let len = count(&bytes[mark.start..], |b| b == b'`');
        let mut range = mark.start + len..mark.end - len;
        let blank = |b: &u8| matches!(b, b' ' | b'\n');
        let inner = &bytes[range.clone()];
        if inner.first().is_some_and(blank)
            && inner.last().is_some_and(blank)
            && !inner.iter().all(blank)
        {
            range = range.start + 1..range.end - 1;
        }
        let text = slice(self.text, range.clone());
        if !text.contains('\n') {
            return self
                .content
                .part(self.outside.0, range, &mut self.out.extra);
        }
        let start = self.out.extra.len();
        self.out
            .extra
            .extend(text.chars().map(|c| if c == '\n' { ' ' } else { c }));
        Str::Extra(start, self.out.extra.len())
    }

    /// Adds plain text, whose source begins with that of `origin`.
    pub(crate) fn add_plain(
        &mut self,
        origin: usize,
        range: Range<usize>,
    ) -> Result<(), MarkdownError> {
        if range.is_empty() {
            return Ok(());
        }
        let source = self.content.range(&(origin..range.end));
        let text = self
            .content
            .part(self.outside.0, range, &mut self.out.extra);
        self.out.leaf(source, Data::Text(text))
    }
}

/// The class of a character beside a delimiter run.
fn class(c: char) -> Class {
    if is_whitespace(c) {
        Class::Whitespace
    } else if is_punctuation(c) {
        Class::Punctuation
    } else {
        Class::Other
    }
}

/// The range of the entries from `start` on that `test` accepts.
fn run_from<T>(entries: &[T], start: usize, test: impl Fn(&T) -> bool) -> Range<usize> {
    let len = entries[start..].iter().take_while(|e| test(e)).count();
    start..start + len
}

/// Adds strikethrough to the spans, which are in the order of their last marks.
///
/// Its runs follow the flanking rules of `*`. A run ends at the nearest run of the
/// same length before it that can begin one, and that stands directly inside the same
/// span, so that no two spans cross.
fn strike(marks: &[Mark], spans: &mut Vec<Span>, storage: &mut Strike) {
    let resolved = spans.len();
    let Strike {
        starts,
        around,
        waiting,
    } = storage;
    starts.clear();
    around.clear();
    waiting.iter_mut().for_each(Vec::clear);
    starts.extend(spans.iter().map(|span| span.open));
    starts.sort_unstable();
    let mut starts = starts.drain(..).peekable();
    let mut closed = 0;
    for (index, mark) in marks.iter().enumerate() {
        while closed < resolved && spans[closed].close == index {
            around.pop();
            drop_after(waiting, spans[closed].open);
            closed += 1;
        }
        if let What::Run {
            delimiter: b'~',
            before,
            after,
        } = mark.what
        {
            let width = mark.end - mark.start;
            let opens = flanks(after, before);
            let begin = waiting[width - 1]
                .last()
                .copied()
                .filter(|begin| around.last().is_none_or(|outer| begin > outer));
            if let Some(open) = begin
                && flanks(before, after)
            {
                waiting[width - 1].pop();
                drop_after(waiting, open);
                spans.push(Span {
                    data: Data::Strikethrough,
                    open,
                    close: index,
                    width,
                });
            } else if opens {
                waiting[width - 1].push(index);
            }
        }
        while starts.next_if_eq(&index).is_some() {
            around.push(index);
        }
    }
    // No mark ends both strikethrough and another span.
    spans.sort_by_key(|span| span.close);
}

/// Whether a run is flanking on the side of `inner`.
fn flanks(inner: Class, outer: Class) -> bool {
    inner != Class::Whitespace && (inner != Class::Punctuation || outer != Class::Other)
}

/// Drops the runs after a mark.
fn drop_after(waiting: &mut [Vec<usize>; 2], mark: usize) {
    for runs in waiting {
        while runs.last().is_some_and(|&run| run > mark) {
            runs.pop();
        }
    }
}
