// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The second pass: the blocks become nodes, with the inlines of their text.

use alloc::vec::Vec;
use core::ops::Range;

use crate::blocks::content::{Content, Names, Str};
use crate::blocks::tree::{Error, Limits as BlockLimits, Line, ListType, Node, NodeId, NodeKind};
use crate::blocks::{parse, tables};
use crate::classes::is_space;
use crate::document::{Data, Target};
use crate::inline::Inlines;
use crate::link::Parts;
use crate::{Alignment, Document, Limits, MarkdownError};

struct Emitter<'a, 'n> {
    out: Document<'a>,
    source: &'a str,
    names: Names<'n>,
    content: Content,
    inlines: Inlines,
}

/// Reads a source and gives the nodes of its document.
pub(crate) fn document<'a>(
    source: &'a str,
    limits: Limits,
    names: Names<'_>,
) -> Result<Document<'a>, MarkdownError> {
    let bounds = BlockLimits {
        bytes: limits.length,
        depth: limits.depth,
        nodes: limits.nodes,
        definitions: limits.definitions,
    };
    let blocks = parse(source, bounds, true).map_err(|error| refusal(error, source, limits))?;
    let mut out = Document::new(source, limits);
    let mut content = Content::default();
    let mut defined = Vec::new();
    // A link can stand before its definition, so all of them are read first.
    for (id, node) in blocks.nodes.iter().enumerate() {
        if let NodeKind::Definition {
            label,
            destination,
            title,
        } = &node.kind
        {
            content.read_text(source, &node.lines);
            let label = content.part(source, label.clone(), &mut out.extra);
            out.labels.push(label);
            let parts = Parts {
                destination: destination.clone(),
                title: title.clone(),
                end: content.text(source).len(),
            };
            let target = Target::read(&content, (source, names), parts, &mut out.extra);
            out.targets.push(target);
            defined.push(id);
        }
    }
    let mut emitter = Emitter {
        out,
        source,
        names,
        content,
        inlines: Inlines::new(blocks.definitions, defined),
    };
    emitter.blocks(&blocks.nodes)?;
    Ok(emitter.out)
}

/// Names the limit of the caller that the block structure exceeds.
const fn refusal(error: Error, source: &str, limits: Limits) -> MarkdownError {
    match error {
        Error::Bytes => MarkdownError::InputTooLong {
            length: source.len(),
            limit: limits.length,
        },
        Error::Depth(offset) => MarkdownError::TooDeep {
            offset,
            limit: limits.depth,
        },
        Error::Nodes(offset) => MarkdownError::TooManyNodes {
            offset,
            limit: limits.nodes,
        },
        Error::Definitions(offset) => MarkdownError::TooManyDefinitions {
            offset,
            limit: limits.definitions,
        },
    }
}

impl Emitter<'_, '_> {
    /// Adds the blocks below the document, which is the first of `nodes`.
    fn blocks(&mut self, nodes: &[Node]) -> Result<(), MarkdownError> {
        // The open containers, each with the blocks that are left after it.
        let mut open: Vec<(&Node, &[NodeId])> = Vec::new();
        let mut left = nodes[0].children.as_slice();
        // Whether the next block is the first one of an item. A definition is no
        // block there.
        let mut first = false;
        let mut definitions = 0;
        loop {
            let Some((&id, after)) = left.split_first() else {
                let Some((container, outer)) = open.pop() else {
                    return Ok(());
                };
                self.out.close(container.range.end);
                left = outer;
                first = false;
                continue;
            };
            left = after;
            let node = &nodes[id];
            let data = match &node.kind {
                NodeKind::BlockQuote => Data::BlockQuote,
                NodeKind::List { list_type, tight } => {
                    let (marker, start) = match *list_type {
                        ListType::Bullet { marker } => (marker, None),
                        ListType::Ordered { delimiter, start } => (delimiter, Some(start)),
                    };
                    Data::List {
                        start,
                        marker,
                        tight: *tight,
                    }
                }
                NodeKind::ListItem => Data::Item,
                NodeKind::Definition { .. } => {
                    self.out
                        .leaf(node.range.clone(), Data::Definition(definitions))?;
                    definitions += 1;
                    continue;
                }
                _ => {
                    self.leaf(node, first)?;
                    first = false;
                    continue;
                }
            };
            self.out.open(node.range.start, data)?;
            open.push((node, left));
            left = &node.children;
            first = matches!(node.kind, NodeKind::ListItem);
        }
    }

    /// Adds a leaf block. `first` says whether it is the first block of an item.
    fn leaf(&mut self, node: &Node, first: bool) -> Result<(), MarkdownError> {
        let start = node.range.start;
        match &node.kind {
            NodeKind::Paragraph => {
                self.out.open(start, Data::Paragraph)?;
                self.content.read_text(self.source, &node.lines);
                let start = if first { self.task_marker()? } else { 0 };
                self.inlines(start)?;
            }
            NodeKind::Heading { level } => {
                self.out.open(start, Data::Heading(*level))?;
                self.content.read_text(self.source, &node.lines);
                self.inlines(0)?;
            }
            NodeKind::IndentedCode => {
                self.out.open(start, Data::CodeBlock(None))?;
                self.literal(&node.lines, Data::Text)?;
            }
            NodeKind::FencedCode { info } => {
                let info = self.info(info);
                self.out.open(start, Data::CodeBlock(Some(info)))?;
                self.literal(&node.lines, Data::Text)?;
            }
            NodeKind::HtmlBlock => {
                self.out.open(start, Data::HtmlBlock)?;
                self.literal(&node.lines, Data::Html)?;
            }
            NodeKind::Table { alignments } => {
                self.out.open(start, Data::Table(alignments.len()))?;
                for (row, line) in node.lines.iter().enumerate() {
                    let range = tables::trim(self.source.as_bytes(), line.text.clone());
                    self.row(range, alignments, row == 0)?;
                }
            }
            // The other kinds hold blocks or are definitions.
            _ => return self.out.leaf(node.range.clone(), Data::ThematicBreak),
        }
        self.out.close(node.range.end);
        Ok(())
    }

    fn inlines(&mut self, start: usize) -> Result<(), MarkdownError> {
        self.inlines.read(
            &self.content,
            start,
            (self.source, self.names),
            &mut self.out,
        )
    }

    fn info(&mut self, line: &Line) -> Str {
        self.content
            .read_text(self.source, core::slice::from_ref(line));
        let len = self.content.text(self.source).len();
        self.content.decoded(
            (self.source, self.names),
            0..len,
            "",
            true,
            &mut self.out.extra,
        )
    }

    fn literal(&mut self, lines: &[Line], data: fn(Str) -> Data) -> Result<(), MarkdownError> {
        self.content.read_literal(self.source, lines);
        for (range, text) in self.content.parts() {
            self.out.leaf(range, data(text))?;
        }
        Ok(())
    }

    /// Adds a row. Cells beyond the columns are left out, and empty ones stand for
    /// those that are missing.
    fn row(
        &mut self,
        row: Range<usize>,
        columns: &[Alignment],
        header: bool,
    ) -> Result<(), MarkdownError> {
        self.out.open(row.start, Data::TableRow(header))?;
        let mut cells = tables::cells(self.source, row.clone());
        for &alignment in columns {
            let cell = cells.next().unwrap_or(row.end..row.end);
            self.out.open(cell.start, Data::TableCell(alignment))?;
            self.content.read_cell(self.source, cell.clone());
            self.inlines(0)?;
            self.out.close(cell.end);
        }
        self.out.close(row.end);
        Ok(())
    }

    /// Reads a task list item marker, adds it and gives the end of the whitespace
    /// after it.
    fn task_marker(&mut self) -> Result<usize, MarkdownError> {
        let text = self.content.text(self.source);
        let mut characters = text.chars();
        let mark = (characters.next() == Some('['))
            .then(|| characters.next())
            .flatten();
        let checked = matches!(mark, Some('x' | 'X'));
        let is_marker = checked || mark.is_some_and(is_space);
        if !is_marker || characters.next() != Some(']') {
            return Ok(0);
        }
        let rest = characters.as_str();
        let content = rest.trim_start_matches(is_space);
        if content.len() == rest.len() {
            return Ok(0);
        }
        let end = text.len() - content.len();
        let marker = self.content.range(&(0..text.len() - rest.len()));
        self.out.leaf(marker, Data::TaskMarker(checked))?;
        Ok(end)
    }
}
