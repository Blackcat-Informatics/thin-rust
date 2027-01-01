// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The nodes of a document and the events over them.

use alloc::{string::String, vec::Vec};
use core::ops::Range;

use crate::blocks::content::{Content, Names, Str, slice};
use crate::link::Parts;
use crate::nodes::Blocks;
use crate::{Limits, MarkdownError};

/// The alignment of a column of a table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Alignment {
    /// The delimiter row states none.
    None,
    /// `:--`
    Left,
    /// `:-:`
    Center,
    /// `--:`
    Right,
}

/// How a link or an image is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LinkKind {
    /// `[text](/destination "title")`
    Inline,
    /// `[text][label]`
    Full,
    /// `[label][]`
    Collapsed,
    /// `[label]`
    Shortcut,
    /// `<destination>`, a URI or an email address.
    Autolink,
    /// A destination in plain text, by the autolink extension.
    ExtendedAutolink,
}

/// A node that holds others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tag<'d> {
    /// A block quote.
    BlockQuote,
    /// A list, which holds items only.
    List {
        /// The number of the first item, or nothing for a bullet list.
        start: Option<u32>,
        /// `-`, `+` or `*`, or the `.` or `)` after a number.
        marker: char,
        /// Whether no blank line stands between the items or between the direct
        /// children of an item. A writer of HTML leaves out the `<p>` of a paragraph
        /// directly inside an item of a tight list.
        tight: bool,
    },
    /// An item of a list.
    Item,
    /// A paragraph.
    Paragraph,
    /// A heading.
    Heading {
        /// The level, from 1 to 6.
        level: u8,
    },
    /// A fenced or an indented code block. It holds [`Event::Text`] only.
    CodeBlock {
        /// The info string of a fenced block, or nothing for an indented one.
        info: Option<&'d str>,
    },
    /// An HTML block. It holds [`Event::Html`] only.
    HtmlBlock,
    /// A table, which holds rows only.
    Table {
        /// The number of cells in every row.
        columns: usize,
    },
    /// A row of a table, which holds cells only.
    TableRow {
        /// Whether it is the header row, which comes first.
        header: bool,
    },
    /// A cell of a table.
    TableCell {
        /// The alignment of its column.
        alignment: Alignment,
    },
    /// Emphasis.
    Emphasis,
    /// Strong emphasis.
    Strong,
    /// Text that is struck through.
    Strikethrough,
    /// A link.
    Link {
        /// How it is written.
        kind: LinkKind,
        /// The destination, with the scheme that an autolink leaves out.
        destination: &'d str,
        /// The title.
        title: Option<&'d str>,
    },
    /// An image. It holds its description.
    Image {
        /// How it is written.
        kind: LinkKind,
        /// The destination.
        destination: &'d str,
        /// The title.
        title: Option<&'d str>,
    },
}

/// One step through a document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event<'d> {
    /// A node begins.
    Start(Tag<'d>),
    /// The node that began last and has not ended yet ends.
    End(Tag<'d>),
    /// Text. One stretch of text can come in several events.
    Text(&'d str),
    /// A code span.
    Code(&'d str),
    /// An HTML tag in text, or a part of an HTML block.
    Html(&'d str),
    /// A line ending in text that is not a hard line break.
    SoftBreak,
    /// A hard line break.
    HardBreak,
    /// A thematic break.
    ThematicBreak,
    /// The marker of a task list item, at the start of its first paragraph. The
    /// whitespace after it is left out.
    TaskMarker {
        /// Whether the task is done.
        checked: bool,
    },
    /// A link reference definition. It has no place in the rendered document.
    Definition {
        /// The label as written, without its brackets.
        label: &'d str,
        /// The destination.
        destination: &'d str,
        /// The title.
        title: Option<&'d str>,
    },
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Data {
    BlockQuote,
    List {
        start: Option<u32>,
        marker: char,
        tight: bool,
    },
    Item,
    Paragraph,
    Heading(u8),
    CodeBlock(Option<Str>),
    HtmlBlock,
    Table(usize),
    TableRow(bool),
    TableCell(Alignment),
    Emphasis,
    Strong,
    Strikethrough,
    Link(LinkKind, usize),
    Image(LinkKind, usize),
    Text(Str),
    Code(Str),
    Html(Str),
    Break(bool),
    ThematicBreak,
    TaskMarker(bool),
    Definition(usize),
}

/// The node of the document that holds the outermost blocks.
const ROOT: usize = usize::MAX;

#[derive(Clone, Debug)]
struct Node {
    range: Range<usize>,
    data: Data,
    /// The node that holds this one.
    parent: usize,
    /// The first node after everything inside this one. It is zero for a node that
    /// holds no others.
    after: usize,
}

/// What a link leads to.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Target {
    pub(crate) destination: Str,
    pub(crate) title: Option<Str>,
}

impl Target {
    /// Decodes the parts of a link.
    pub(crate) fn read(
        content: &Content,
        outside: (&str, Names<'_>),
        parts: Parts,
        extra: &mut String,
    ) -> Self {
        let mut text = |range| content.decoded(outside, range, "", true, extra);
        Self {
            destination: text(parts.destination),
            title: parts.title.map(text),
        }
    }
}

/// A parsed document.
#[derive(Debug)]
pub struct Document<'a> {
    source: &'a str,
    /// The decoded texts that do not stand in the source.
    pub(crate) extra: String,
    nodes: Blocks<Node>,
    /// The targets of links. The first ones belong to `labels`.
    pub(crate) targets: Vec<Target>,
    /// The label of each link reference definition.
    pub(crate) labels: Vec<Str>,
    pub(crate) limits: Limits,
    /// The innermost open node.
    current: usize,
    depth: usize,
    /// How many of the open nodes are links.
    open_links: usize,
}

impl<'a> Document<'a> {
    /// A document without nodes, with room for `blocks` of them and for the parts of
    /// `definitions`.
    pub(crate) fn new(source: &'a str, limits: Limits, blocks: usize, definitions: usize) -> Self {
        Self {
            source,
            extra: String::new(),
            nodes: Blocks::with_capacity(blocks),
            targets: Vec::with_capacity(definitions),
            labels: Vec::with_capacity(definitions),
            limits,
            current: ROOT,
            depth: 0,
            open_links: 0,
        }
    }

    /// The source that was read.
    #[must_use]
    pub const fn source(&self) -> &'a str {
        self.source
    }

    /// Walks the document. Each event comes with its byte range in
    /// [`source`](Self::source). The start and the end of a node both have the range
    /// of the whole node.
    #[must_use]
    pub const fn events(&self) -> Events<'_> {
        Events {
            document: self,
            next: 0,
            current: ROOT,
        }
    }

    pub(crate) fn leaf(&mut self, range: Range<usize>, data: Data) -> Result<(), MarkdownError> {
        if self.nodes.len() >= self.limits.nodes {
            return Err(MarkdownError::TooManyNodes {
                offset: range.start,
                limit: self.limits.nodes,
            });
        }
        self.nodes.push(Node {
            range,
            data,
            parent: self.current,
            after: 0,
        });
        Ok(())
    }

    pub(crate) fn open(&mut self, start: usize, data: Data) -> Result<(), MarkdownError> {
        if self.depth >= self.limits.depth {
            return Err(MarkdownError::TooDeep {
                offset: start,
                limit: self.limits.depth,
            });
        }
        self.leaf(start..start, data)?;
        self.open_links += usize::from(matches!(data, Data::Link(..)));
        self.current = self.nodes.len() - 1;
        self.depth += 1;
        Ok(())
    }

    /// Ends the innermost open node.
    pub(crate) fn close(&mut self, end: usize) {
        let after = self.nodes.len();
        let node = &mut self.nodes[self.current];
        node.range.end = end;
        node.after = after;
        self.open_links -= usize::from(matches!(node.data, Data::Link(..)));
        self.current = node.parent;
        self.depth -= 1;
    }

    /// Whether a link is open.
    pub(crate) const fn is_in_link(&self) -> bool {
        self.open_links > 0
    }

    fn text(&self, text: Str) -> &str {
        match text {
            Str::Source(start, end) => slice(self.source, start..end),
            Str::Extra(start, end) => slice(&self.extra, start..end),
            Str::Fixed(text) => text,
        }
    }

    fn target(&self, target: usize) -> (&str, Option<&str>) {
        let target = self.targets[target];
        (
            self.text(target.destination),
            target.title.map(|title| self.text(title)),
        )
    }

    /// Describes a node that holds others.
    fn tag(&self, data: Data) -> Result<Tag<'_>, Event<'_>> {
        Ok(match data {
            Data::BlockQuote => Tag::BlockQuote,
            Data::List {
                start,
                marker,
                tight,
            } => Tag::List {
                start,
                marker,
                tight,
            },
            Data::Item => Tag::Item,
            Data::Paragraph => Tag::Paragraph,
            Data::Heading(level) => Tag::Heading { level },
            Data::CodeBlock(info) => Tag::CodeBlock {
                info: info.map(|info| self.text(info)),
            },
            Data::HtmlBlock => Tag::HtmlBlock,
            Data::Table(columns) => Tag::Table { columns },
            Data::TableRow(header) => Tag::TableRow { header },
            Data::TableCell(alignment) => Tag::TableCell { alignment },
            Data::Emphasis => Tag::Emphasis,
            Data::Strong => Tag::Strong,
            Data::Strikethrough => Tag::Strikethrough,
            Data::Link(kind, target) => {
                let (destination, title) = self.target(target);
                Tag::Link {
                    kind,
                    destination,
                    title,
                }
            }
            Data::Image(kind, target) => {
                let (destination, title) = self.target(target);
                Tag::Image {
                    kind,
                    destination,
                    title,
                }
            }
            leaf => return Err(self.leaf_event(leaf)),
        })
    }

    /// Describes a node that holds no others.
    fn leaf_event(&self, data: Data) -> Event<'_> {
        match data {
            Data::Text(text) => Event::Text(self.text(text)),
            Data::Code(text) => Event::Code(self.text(text)),
            Data::Html(text) => Event::Html(self.text(text)),
            Data::Break(true) => Event::HardBreak,
            Data::Break(false) => Event::SoftBreak,
            Data::TaskMarker(checked) => Event::TaskMarker { checked },
            Data::Definition(index) => {
                let (destination, title) = self.target(index);
                Event::Definition {
                    label: self.text(self.labels[index]),
                    destination,
                    title,
                }
            }
            _ => Event::ThematicBreak,
        }
    }
}

/// The events of a [`Document`] with their byte ranges, in document order.
#[derive(Clone, Debug)]
pub struct Events<'d> {
    document: &'d Document<'d>,
    next: usize,
    current: usize,
}

impl<'d> Iterator for Events<'d> {
    type Item = (Event<'d>, Range<usize>);

    fn next(&mut self) -> Option<Self::Item> {
        let nodes = &self.document.nodes;
        if let Some(node) = nodes.get(self.current)
            && node.after == self.next
        {
            self.current = node.parent;
            let event = self
                .document
                .tag(node.data)
                .map_or_else(core::convert::identity, Event::End);
            return Some((event, node.range.clone()));
        }
        let node = nodes.get(self.next)?;
        let event = match self.document.tag(node.data) {
            Ok(tag) => {
                self.current = self.next;
                Event::Start(tag)
            }
            Err(leaf) => leaf,
        };
        self.next += 1;
        Some((event, node.range.clone()))
    }
}

impl core::iter::FusedIterator for Events<'_> {}
