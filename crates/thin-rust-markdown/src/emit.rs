// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The second pass: the blocks become nodes, with the inlines of their text.

use alloc::vec::Vec;
use core::ops::Range;

use crate::blocks::content::{Content, Names, Str};
use crate::blocks::tree::{Error, Limits as BlockLimits, ListType, Node, NodeId, NodeKind, Tree};
use crate::blocks::{Work, parse, tables};
use crate::classes::is_space;
use crate::document::{Data, Target};
use crate::inline::Inlines;
use crate::link::Parts;
use crate::{Document, Limits, MarkdownError};

/// Storage that [`parse_in`](crate::parse_in) uses while it reads a document. It holds
/// nothing of a document that has been read, so each document stays valid while the
/// same storage serves the next one.
#[derive(Debug, Default)]
pub struct Scratch {
    blocks: Work,
    content: Content,
    inlines: Inlines,
    open: Vec<NodeId>,
}

impl Scratch {
    /// Empty storage. The first document that uses it allocates.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The bytes of capacity that the storage holds between two documents.
    #[must_use]
    pub fn capacity_bytes(&self) -> usize {
        self.blocks.capacity_bytes()
            + self.content.capacity_bytes()
            + self.inlines.capacity_bytes()
            + self.open.capacity() * size_of::<NodeId>()
    }

    /// Gives back all of the storage. The next document allocates again.
    pub fn release_capacity(&mut self) {
        *self = Self::default();
    }
}

struct Emitter<'a, 'w> {
    out: Document<'a>,
    source: &'a str,
    names: Names<'w>,
    tree: &'w Tree,
    content: &'w mut Content,
    inlines: &'w mut Inlines,
}

/// Reads a source and gives the nodes of its document.
pub(crate) fn document<'a>(
    source: &'a str,
    limits: Limits,
    names: Names<'_>,
    scratch: &mut Scratch,
) -> Result<Document<'a>, MarkdownError> {
    let bounds = BlockLimits {
        bytes: limits.length,
        depth: limits.depth,
        nodes: limits.nodes,
        definitions: limits.definitions,
    };
    let Scratch {
        blocks,
        content,
        inlines,
        open,
    } = scratch;
    parse(source, bounds, true, blocks, content).map_err(|error| refusal(error, source, limits))?;
    let tree = &blocks.tree;
    // The root is a block and no node of the document. Inlines come on top of these.
    let mut out = Document::new(source, limits, tree.nodes.len() - 1, tree.definitions.len());
    // A link can stand before its definition, so all of them are read first.
    for definition in &tree.definitions {
        content.read_text(source, &tree.lines[definition.lines.clone()]);
        let label = content.part(source, definition.label.clone(), &mut out.extra);
        out.labels.push(label);
        let parts = Parts {
            destination: definition.destination.clone(),
            title: definition.title.clone(),
            end: content.text(source).len(),
        };
        let target = Target::read(content, (source, names), parts, &mut out.extra);
        out.targets.push(target);
    }
    let mut emitter = Emitter {
        out,
        source,
        names,
        tree,
        content,
        inlines,
    };
    emitter.blocks(open)?;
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
    /// Adds the blocks below the document. `open` is storage for the containers
    /// around the next block.
    fn blocks(&mut self, open: &mut Vec<NodeId>) -> Result<(), MarkdownError> {
        let nodes = self.tree.nodes.as_slice();
        open.clear();
        // Whether the next block is the first one of an item. A definition is no
        // block there.
        let mut first = false;
        for id in 1..=nodes.len() {
            while let Some(container) = open.pop_if(|container| nodes[*container].after == id) {
                self.out.close(nodes[container].range.end);
                first = false;
            }
            let Some(node) = nodes.get(id) else {
                break;
            };
            let data = match node.kind {
                NodeKind::BlockQuote => Data::BlockQuote,
                NodeKind::List { list_type, tight } => {
                    let (marker, start) = match list_type {
                        ListType::Bullet { marker } => (marker, None),
                        ListType::Ordered { delimiter, start } => (delimiter, Some(start)),
                    };
                    Data::List {
                        start,
                        marker,
                        tight,
                    }
                }
                NodeKind::ListItem => Data::Item,
                NodeKind::Definition(index) => {
                    self.out.leaf(node.range.clone(), Data::Definition(index))?;
                    continue;
                }
                _ => {
                    self.leaf(node, first)?;
                    first = false;
                    continue;
                }
            };
            self.out.open(node.range.start, data)?;
            open.push(id);
            first = matches!(node.kind, NodeKind::ListItem);
        }
        Ok(())
    }

    /// Adds a leaf block. `first` says whether it is the first block of an item.
    fn leaf(&mut self, node: &Node, first: bool) -> Result<(), MarkdownError> {
        let start = node.range.start;
        let lines = node.lines.clone();
        match &node.kind {
            NodeKind::Paragraph => {
                self.out.open(start, Data::Paragraph)?;
                self.content.read_text(self.source, &self.tree.lines[lines]);
                let start = if first { self.task_marker()? } else { 0 };
                self.inlines(start)?;
            }
            NodeKind::Heading { level } => {
                self.out.open(start, Data::Heading(*level))?;
                self.content.read_text(self.source, &self.tree.lines[lines]);
                self.inlines(0)?;
            }
            NodeKind::IndentedCode => {
                self.out.open(start, Data::CodeBlock(None))?;
                self.literal(lines, Data::Text)?;
            }
            NodeKind::FencedCode => {
                let content = lines.start + 1..lines.end;
                let info = self.info(lines.start..content.start);
                self.out.open(start, Data::CodeBlock(Some(info)))?;
                self.literal(content, Data::Text)?;
            }
            NodeKind::HtmlBlock => {
                self.out.open(start, Data::HtmlBlock)?;
                self.literal(lines, Data::Html)?;
            }
            NodeKind::Table { columns } => {
                let alignments = &self.tree.alignments[columns.clone()];
                self.out.open(start, Data::Table(alignments.len()))?;
                for (row, line) in self.tree.lines[lines].iter().enumerate() {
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
            self.content,
            start,
            (self.source, self.names),
            &self.tree.labels,
            &mut self.out,
        )
    }

    fn info(&mut self, line: Range<usize>) -> Str {
        self.content.read_text(self.source, &self.tree.lines[line]);
        let len = self.content.text(self.source).len();
        self.content.decoded(
            (self.source, self.names),
            0..len,
            "",
            true,
            &mut self.out.extra,
        )
    }

    fn literal(&mut self, lines: Range<usize>, data: fn(Str) -> Data) -> Result<(), MarkdownError> {
        self.content
            .read_literal(self.source, &self.tree.lines[lines]);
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
        columns: &[crate::Alignment],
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
