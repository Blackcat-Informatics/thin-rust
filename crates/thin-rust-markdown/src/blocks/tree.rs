// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The block tree and the builder that enforces the limits.

use alloc::vec::Vec;
use core::ops::Range;

use super::labels::Labels;
use crate::Alignment;

/// Index of a node in [`Tree::nodes`].
pub(crate) type NodeId = usize;

/// The largest accepted values. The document node counts for neither depth
/// nor nodes.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Limits {
    /// Input length in bytes.
    pub(crate) bytes: usize,
    /// Nested blocks. A thematic break or definition does not count.
    pub(crate) depth: usize,
    pub(crate) nodes: usize,
    /// Link reference definitions, repeated ones included.
    pub(crate) definitions: usize,
}

/// The limit an input exceeds, with the byte offset of the first block
/// beyond it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Error {
    Bytes,
    Depth(usize),
    Nodes(usize),
    Definitions(usize),
}

/// One content line of a leaf block, as source positions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Line {
    pub(crate) text: Range<usize>,
    /// The end of the line ending, which begins where the text ends. A line that
    /// needs no ending has the end of its text here.
    pub(crate) next: usize,
    /// Columns that a partly consumed tab, the byte before `text`, leaves
    /// before the text.
    pub(crate) columns: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ListType {
    Bullet { marker: char },
    Ordered { delimiter: char, start: u32 },
}

impl ListType {
    /// Whether items of the two types belong to one list.
    pub(crate) fn same_list(self, other: ListType) -> bool {
        match (self, other) {
            (ListType::Bullet { marker: a }, ListType::Bullet { marker: b })
            | (ListType::Ordered { delimiter: a, .. }, ListType::Ordered { delimiter: b, .. }) => {
                a == b
            }
            _ => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum NodeKind {
    Document,
    BlockQuote,
    List {
        list_type: ListType,
        tight: bool,
    },
    ListItem,
    ThematicBreak,
    Heading {
        level: u8,
    },
    Paragraph,
    IndentedCode,
    /// The first line is the trimmed info string, for `Content::read_text`. The
    /// others are the content.
    FencedCode,
    HtmlBlock,
    /// The index of the definition in [`Tree::definitions`].
    Definition(usize),
    /// The node's lines are the rows, header first, without the delimiter
    /// row. `tables::cells` gives the cells of one.
    Table {
        /// The place of the columns in [`Tree::alignments`].
        columns: Range<usize>,
    },
}

/// A link reference definition, as ranges of the text that `Content::read_text`
/// gives for its lines, without brackets and quotes.
#[derive(Clone, Debug)]
pub(crate) struct Definition {
    pub(crate) label: Range<usize>,
    pub(crate) destination: Range<usize>,
    pub(crate) title: Option<Range<usize>>,
    /// Its place in [`Tree::lines`].
    pub(crate) lines: Range<usize>,
}

#[derive(Clone, Debug)]
pub(crate) struct Node {
    pub(crate) kind: NodeKind,
    /// Source byte range; holds the ranges of everything inside.
    pub(crate) range: Range<usize>,
    /// The place of the content lines of a leaf block in [`Tree::lines`]; empty for
    /// containers.
    pub(crate) lines: Range<usize>,
    /// The first node after everything inside this one, once it is closed.
    pub(crate) after: NodeId,
    depth: usize,
    first_line: usize,
    last_line: usize,
}

impl Node {
    /// Whether a blank line lies between this node and the one before it.
    pub(crate) const fn is_apart_from(&self, before: &Node) -> bool {
        self.first_line > before.last_line + 1
    }
}

/// The blocks of a document, in document order. A block is added while all blocks
/// around it are open, so what is inside a block comes directly after it. Only one
/// leaf is open at a time, so the lines of each stand together too.
#[derive(Debug, Default)]
pub(crate) struct Tree {
    /// Node 0 is the document.
    pub(crate) nodes: Vec<Node>,
    pub(crate) lines: Vec<Line>,
    pub(crate) alignments: Vec<Alignment>,
    /// Repeated ones included.
    pub(crate) definitions: Vec<Definition>,
    /// First definition of each label.
    pub(crate) labels: Labels,
    limits: Limits,
}

impl Tree {
    /// Forgets the last document, keeps the storage, and adds the node of a new one.
    pub(crate) fn reset(&mut self, limits: Limits, input_len: usize) -> Result<(), Error> {
        self.nodes.clear();
        self.lines.clear();
        self.alignments.clear();
        self.definitions.clear();
        self.labels.clear();
        self.limits = limits;
        if input_len > limits.bytes {
            return Err(Error::Bytes);
        }
        self.push(NodeKind::Document, 0..input_len, 0, 0);
        Ok(())
    }

    pub(crate) fn capacity_bytes(&self) -> usize {
        self.nodes.capacity() * size_of::<Node>()
            + self.lines.capacity() * size_of::<Line>()
            + self.alignments.capacity() * size_of::<Alignment>()
            + self.definitions.capacity() * size_of::<Definition>()
            + self.labels.capacity_bytes()
    }

    fn push(&mut self, kind: NodeKind, range: Range<usize>, line: usize, depth: usize) -> NodeId {
        let id = self.nodes.len();
        let lines = self.lines.len();
        self.nodes.push(Node {
            kind,
            range,
            lines: lines..lines,
            after: id + 1,
            depth,
            first_line: line,
            last_line: line,
        });
        id
    }

    /// Appends a child that starts at byte `start` on `line`; its range is
    /// empty until it is extended.
    pub(crate) fn add(
        &mut self,
        parent: NodeId,
        kind: NodeKind,
        start: usize,
        line: usize,
    ) -> Result<NodeId, Error> {
        let depth = self.nodes[parent].depth + 1;
        let nests = !matches!(kind, NodeKind::ThematicBreak | NodeKind::Definition(_));
        if nests && depth > self.limits.depth {
            return Err(Error::Depth(start));
        }
        // The document is one node more than the limit counts.
        if self.nodes.len() > self.limits.nodes {
            return Err(Error::Nodes(start));
        }
        Ok(self.push(kind, start..start, line, depth))
    }

    /// Appends a definition with its label as written. `parts` has no lines yet.
    pub(crate) fn add_definition(
        &mut self,
        parent: NodeId,
        mut parts: Definition,
        label: &str,
        lines: &[Line],
        (start, line): (usize, usize),
    ) -> Result<NodeId, Error> {
        let index = self.definitions.len();
        if index == self.limits.definitions {
            return Err(Error::Definitions(start));
        }
        let id = self.add(parent, NodeKind::Definition(index), start, line)?;
        self.add_lines(id, lines.iter().cloned());
        parts.lines = self.nodes[id].lines.clone();
        self.definitions.push(parts);
        self.labels.insert(label, index);
        Ok(id)
    }

    /// Appends lines to the last leaf.
    pub(crate) fn add_lines(&mut self, id: NodeId, lines: impl IntoIterator<Item = Line>) {
        self.lines.extend(lines);
        self.nodes[id].lines.end = self.lines.len();
    }

    /// Keeps the first `count` lines of the last leaf.
    pub(crate) fn truncate_lines(&mut self, id: NodeId, count: usize) {
        let lines = &mut self.nodes[id].lines;
        lines.end = lines.start + count;
        self.lines.truncate(lines.end);
    }

    /// Ends a node, which then holds every node after it.
    pub(crate) fn close(&mut self, id: NodeId) {
        self.nodes[id].after = self.nodes.len();
    }

    /// The nodes directly inside a closed node.
    pub(crate) fn children(&self, id: NodeId) -> impl Iterator<Item = (NodeId, &Node)> {
        let end = self.nodes[id].after;
        let mut next = id + 1;
        core::iter::from_fn(move || {
            let child = next;
            let node = self.nodes[..end].get(child)?;
            next = node.after;
            Some((child, node))
        })
    }

    /// Moves the end of a node forward.
    pub(crate) fn extend(&mut self, id: NodeId, end: usize, line: usize) {
        let node = &mut self.nodes[id];
        node.range.end = node.range.end.max(end);
        node.last_line = node.last_line.max(line);
    }

    /// Extends `parent` over `child`.
    pub(crate) fn cover(&mut self, parent: NodeId, child: NodeId) {
        let Node {
            range, last_line, ..
        } = &self.nodes[child];
        let (end, line) = (range.end, *last_line);
        self.extend(parent, end, line);
    }

    pub(crate) fn first_line(&self, id: NodeId) -> usize {
        self.nodes[id].first_line
    }
}
