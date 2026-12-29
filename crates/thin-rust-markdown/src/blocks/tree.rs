// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The block tree and the builder that enforces the limits.

use alloc::string::String;
use alloc::vec::Vec;
use core::ops::Range;

use super::labels::Definitions;
use crate::Alignment;

/// Index of a node in [`Document::nodes`].
pub(crate) type NodeId = usize;

/// The largest accepted values. The document node counts for neither depth
/// nor nodes.
#[derive(Clone, Copy, Debug)]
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
    /// The line ending; empty at the end of the input.
    pub(crate) ending: Range<usize>,
    /// Columns that a partly consumed tab, the byte before `text`, leaves
    /// before the text.
    pub(crate) columns: u8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ListType {
    Bullet { marker: char },
    Ordered { delimiter: char, start: u32 },
}

impl ListType {
    /// Whether items of the two types belong to one list.
    pub(crate) fn same_list(&self, other: &ListType) -> bool {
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
    /// `info` is the trimmed info string, one line for `Content::read_text`.
    FencedCode {
        info: Line,
    },
    HtmlBlock,
    /// Ranges of the text that `Content::read_text` gives for the node's
    /// lines, without brackets and quotes.
    Definition {
        label: Range<usize>,
        destination: Range<usize>,
        title: Option<Range<usize>>,
    },
    /// The node's lines are the rows, header first, without the delimiter
    /// row. `tables::cells` gives the cells of one.
    Table {
        alignments: Vec<Alignment>,
    },
}

#[derive(Clone, Debug)]
pub(crate) struct Node {
    pub(crate) kind: NodeKind,
    /// Source byte range; holds the ranges of all children.
    pub(crate) range: Range<usize>,
    /// Content lines of a leaf block; empty for containers.
    pub(crate) lines: Vec<Line>,
    pub(crate) children: Vec<NodeId>,
}

#[derive(Debug)]
pub(crate) struct Document {
    /// Node 0 is the document.
    pub(crate) nodes: Vec<Node>,
    /// First definition of each label.
    pub(crate) definitions: Definitions,
}

struct Extent {
    depth: usize,
    first_line: usize,
    last_line: usize,
}

/// Tree under construction.
pub(crate) struct Tree {
    pub(crate) nodes: Vec<Node>,
    extents: Vec<Extent>,
    definitions: Definitions,
    /// Definitions so far, repeated ones included.
    defined: usize,
    limits: Limits,
}

impl Tree {
    pub(crate) fn new(limits: Limits, input_len: usize) -> Result<Tree, Error> {
        if input_len > limits.bytes {
            return Err(Error::Bytes);
        }
        let mut tree = Tree {
            nodes: Vec::new(),
            extents: Vec::new(),
            definitions: Definitions::default(),
            defined: 0,
            limits,
        };
        tree.push(NodeKind::Document, 0..input_len, 0, 0);
        Ok(tree)
    }

    pub(crate) fn finish(self) -> Document {
        Document {
            nodes: self.nodes,
            definitions: self.definitions,
        }
    }

    fn push(&mut self, kind: NodeKind, range: Range<usize>, line: usize, depth: usize) -> NodeId {
        self.nodes.push(Node {
            kind,
            range,
            lines: Vec::new(),
            children: Vec::new(),
        });
        self.extents.push(Extent {
            depth,
            first_line: line,
            last_line: line,
        });
        self.nodes.len() - 1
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
        let depth = self.extents[parent].depth + 1;
        let nests = !matches!(kind, NodeKind::ThematicBreak | NodeKind::Definition { .. });
        if nests && depth > self.limits.depth {
            return Err(Error::Depth(start));
        }
        // The document is one node more than the limit counts.
        if self.nodes.len() > self.limits.nodes {
            return Err(Error::Nodes(start));
        }
        let id = self.push(kind, start..start, line, depth);
        self.nodes[parent].children.push(id);
        Ok(id)
    }

    /// Appends a definition with its label in matching form.
    pub(crate) fn add_definition(
        &mut self,
        parent: NodeId,
        kind: NodeKind,
        label: String,
        start: usize,
        line: usize,
    ) -> Result<NodeId, Error> {
        if self.defined == self.limits.definitions {
            return Err(Error::Definitions(start));
        }
        let id = self.add(parent, kind, start, line)?;
        self.defined += 1;
        self.definitions.insert(label, id);
        Ok(id)
    }

    /// Moves the end of a node forward.
    pub(crate) fn extend(&mut self, id: NodeId, end: usize, line: usize) {
        let range = &mut self.nodes[id].range;
        range.end = range.end.max(end);
        let extent = &mut self.extents[id];
        extent.last_line = extent.last_line.max(line);
    }

    /// Extends `parent` over `child`.
    pub(crate) fn cover(&mut self, parent: NodeId, child: NodeId) {
        let end = self.nodes[child].range.end;
        let line = self.extents[child].last_line;
        self.extend(parent, end, line);
    }

    pub(crate) fn first_line(&self, id: NodeId) -> usize {
        self.extents[id].first_line
    }

    pub(crate) fn last_line(&self, id: NodeId) -> usize {
        self.extents[id].last_line
    }
}
