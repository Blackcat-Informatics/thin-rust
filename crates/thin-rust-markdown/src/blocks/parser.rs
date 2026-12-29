// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The line-by-line driver over an explicit stack of open blocks.

use alloc::vec;
use alloc::vec::Vec;
use core::mem;
use core::ops::Range;

use super::containers::{self, ItemStart};
use super::content::{Content, slice};
use super::definitions;
use super::labels::normalize;
use super::leaves::{self, Fence, HtmlKind};
use super::lines::{self, Cursor, is_space_or_tab};
use super::tables;
use super::tree::{Document, Error, Limits, Line, ListType, NodeId, NodeKind, Tree};
use super::work::step;

/// Parses the block structure of `source`, with pipe tables if `tables`.
///
/// # Errors
///
/// The first limit that the source exceeds.
pub(crate) fn parse(source: &str, limits: Limits, tables: bool) -> Result<Document, Error> {
    let mut parser = Parser {
        source,
        tables,
        tree: Tree::new(limits, source.len())?,
        open: vec![Open {
            id: 0,
            state: State::Document,
        }],
        paragraph: Paragraph::default(),
        content: Content::default(),
    };
    for line in lines::split(source) {
        parser.line(Cursor::new(source, line))?;
    }
    parser.close_to(1)?;
    Ok(parser.tree.finish())
}

#[derive(Clone, Copy)]
struct Open {
    id: NodeId,
    state: State,
}

#[derive(Clone, Copy)]
enum State {
    Document,
    Quote,
    List,
    Item {
        offset: usize,
        has_child: bool,
    },
    /// Its text decides what it becomes, so it has no node yet and its entry
    /// names its container.
    Paragraph,
    Fenced(Fence),
    /// Content lines up to the last one that is not blank.
    Indented {
        lines: usize,
    },
    Html(HtmlKind),
    Table,
}

/// The lines of the open paragraph after their container prefixes.
#[derive(Default)]
struct Paragraph {
    lines: Vec<Line>,
    marks: Vec<Mark>,
}

struct Mark {
    /// Offset of the first character that is no space or tab.
    first: usize,
    indent: usize,
    number: usize,
    /// The line does not continue every open container.
    lazy: bool,
}

impl Paragraph {
    /// Line `i` without its indentation.
    fn trimmed(&self, i: usize) -> Line {
        Line {
            text: self.marks[i].first..self.lines[i].text.end,
            ending: self.lines[i].ending.clone(),
            columns: 0,
        }
    }
}

struct Parser<'s> {
    source: &'s str,
    tables: bool,
    tree: Tree,
    open: Vec<Open>,
    paragraph: Paragraph,
    /// For the text of paragraphs that may begin with definitions.
    content: Content,
}

impl Parser<'_> {
    fn tip(&self) -> Open {
        // The document entry is never popped.
        self.open[self.open.len() - 1]
    }

    fn in_paragraph(&self) -> bool {
        matches!(self.tip().state, State::Paragraph)
    }

    fn line(&mut self, mut cursor: Cursor<'_>) -> Result<(), Error> {
        let matched = self.match_containers(&mut cursor);
        if self.continue_literal(matched, &mut cursor)? {
            return Ok(());
        }
        self.start_blocks(matched, cursor)
    }

    /// Consumes the prefixes of the open containers that the line continues
    /// and returns how many stack entries stay.
    fn match_containers(&mut self, cursor: &mut Cursor<'_>) -> usize {
        let mut matched = 1;
        for entry in &self.open[1..] {
            step(1);
            match entry.state {
                State::Quote if containers::quote_marker(cursor) => {
                    self.tree
                        .extend(entry.id, marker_end(cursor), cursor.line.number);
                }
                State::List => {}
                State::Item { offset, has_child } => {
                    // An item may begin with one blank line only.
                    let continues = if cursor.is_blank() {
                        has_child
                    } else {
                        cursor.indent() >= offset
                    };
                    if !continues {
                        break;
                    }
                    cursor.skip_columns(offset);
                }
                _ => break,
            }
            matched += 1;
        }
        matched
    }

    /// Gives the line to an open code or HTML block whose containers all
    /// continue. Returns whether the line is used up.
    fn continue_literal(&mut self, matched: usize, cursor: &mut Cursor<'_>) -> Result<bool, Error> {
        let Open { id, state } = self.tip();
        if matched + 1 != self.open.len() {
            return Ok(false);
        }
        match state {
            State::Fenced(fence) => {
                if cursor.indent() <= 3 && leaves::closes_fence(fence, cursor.after_indent()) {
                    self.tree.extend(id, cursor.line.next, cursor.line.number);
                    self.close_to(matched)?;
                } else {
                    self.tree.extend(id, cursor.line.next, cursor.line.number);
                    cursor.skip_columns(fence.indent);
                    self.tree.nodes[id].lines.push(cursor.rest());
                }
            }
            State::Indented { .. } => {
                if cursor.indent() < 4 && !cursor.is_blank() {
                    self.close_to(matched)?;
                    return Ok(false);
                }
                cursor.skip_columns(4);
                self.tree.nodes[id].lines.push(cursor.rest());
                if !cursor.is_blank() {
                    self.open[matched].state = State::Indented {
                        lines: self.tree.nodes[id].lines.len(),
                    };
                }
            }
            State::Html(kind) => {
                if kind.ends_at_blank() && cursor.is_blank() {
                    return Ok(false);
                }
                self.tree.extend(id, cursor.line.next, cursor.line.number);
                self.tree.nodes[id].lines.push(cursor.rest());
                if kind.ends_on(cursor.after_indent()) {
                    self.close_to(matched)?;
                }
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// Opens the containers that begin on the line, then gives the rest to a
    /// new leaf or to the open paragraph or table.
    fn start_blocks(&mut self, mut matched: usize, mut cursor: Cursor<'_>) -> Result<(), Error> {
        while !cursor.is_blank() {
            step(1);
            if self.start_leaf(matched, &cursor)? {
                return Ok(());
            }
            let start = cursor.next_offset();
            if containers::quote_marker(&mut cursor) {
                self.close_to(matched)?;
                let id = self.add(NodeKind::BlockQuote, start, cursor.line.number)?;
                self.tree
                    .extend(id, marker_end(&cursor), cursor.line.number);
                self.open.push(Open {
                    id,
                    state: State::Quote,
                });
            } else if let Some((item, after)) = containers::list_marker(&cursor)
                .filter(|(item, _)| !self.in_paragraph() || self.may_interrupt(matched, item))
                .filter(|_| cursor.indent() <= 3)
            {
                self.close_to(matched)?;
                cursor = after;
                self.open_item(item, start, &cursor)?;
            } else {
                break;
            }
            matched = self.open.len();
        }

        if cursor.is_blank() {
            return self.close_to(matched);
        }
        let continues = matched + 1 == self.open.len();
        if let Open {
            id,
            state: State::Table,
        } = self.tip()
            && continues
        {
            self.tree.extend(id, cursor.line.end, cursor.line.number);
            self.tree.nodes[id].lines.push(cursor.trimmed());
            return Ok(());
        }
        if self.in_paragraph() && continues && self.start_table(&cursor)? {
            return Ok(());
        }
        let lazy = self.in_paragraph() && !continues;
        if !self.in_paragraph() {
            self.close_to(matched)?;
            let id = self.container()?;
            self.open.push(Open {
                id,
                state: State::Paragraph,
            });
        }
        self.paragraph.lines.push(cursor.trimmed());
        self.paragraph.marks.push(Mark {
            first: cursor.next_offset(),
            indent: cursor.indent(),
            number: cursor.line.number,
            lazy,
        });
        Ok(())
    }

    /// Starts a leaf block other than a paragraph or table. Returns whether
    /// the line begins one.
    fn start_leaf(&mut self, matched: usize, cursor: &Cursor<'_>) -> Result<bool, Error> {
        let start = cursor.next_offset();
        let line = cursor.line;
        if cursor.indent() > 3 {
            if self.in_paragraph() {
                return Ok(false);
            }
            self.close_to(matched)?;
            let id = self.add(NodeKind::IndentedCode, cursor.offset(), line.number)?;
            let mut content = *cursor;
            content.skip_columns(4);
            self.tree.nodes[id].lines.push(content.rest());
            self.open.push(Open {
                id,
                state: State::Indented { lines: 1 },
            });
            return Ok(true);
        }
        let text = cursor.after_indent();
        if let Some((level, content)) = leaves::atx_heading(text) {
            self.close_to(matched)?;
            let id = self.add(NodeKind::Heading { level }, start, line.number)?;
            self.tree.nodes[id].lines.push(Line {
                text: start + content.start..start + content.end,
                ending: line.end..line.next,
                columns: 0,
            });
            self.finish_leaf(id, line.end, line.number);
        } else if let Some((fence, info)) = leaves::opening_fence(text, cursor.indent()) {
            self.close_to(matched)?;
            let end = start + info.end;
            let info = Line {
                text: start + info.start..end,
                ending: end..end,
                columns: 0,
            };
            let id = self.add(NodeKind::FencedCode { info }, start, line.number)?;
            self.tree.extend(id, line.next, line.number);
            self.open.push(Open {
                id,
                state: State::Fenced(fence),
            });
        } else if let Some(kind) = leaves::html_start(text)
            .filter(|kind| !self.in_paragraph() || kind.can_interrupt_paragraph())
        {
            self.close_to(matched)?;
            // The indentation of the first line is content, as on every other line.
            let id = self.add(NodeKind::HtmlBlock, cursor.offset(), line.number)?;
            self.tree.nodes[id].lines.push(cursor.rest());
            self.tree.extend(id, line.next, line.number);
            self.open.push(Open {
                id,
                state: State::Html(kind),
            });
            if kind.ends_on(text) {
                self.close_to(self.open.len() - 1)?;
            }
        } else if !self.start_setext(matched, cursor)? {
            if !cursor.at_thematic_break() {
                return Ok(false);
            }
            self.close_to(matched)?;
            let id = self.add(NodeKind::ThematicBreak, start, line.number)?;
            self.finish_leaf(id, line.end, line.number);
        }
        Ok(true)
    }

    /// Whether an item may start on a line that would otherwise continue a
    /// paragraph. The paragraph must be in the containers that the line continues:
    /// a line that leaves the item, or that changes the list type at column zero,
    /// starts its own block. Within the matched paragraph, a later item of a list
    /// may interrupt it; a first item needs content and, if ordered, the number 1.
    fn may_interrupt(&self, matched: usize, item: &ItemStart) -> bool {
        matched + 1 != self.open.len()
            || self.joins(self.open[matched - 1], item)
            || !(item.blank
                || matches!(item.list_type, ListType::Ordered { start, .. } if start != 1))
    }

    /// Whether `entry` is a list that `item` belongs to.
    fn joins(&self, entry: Open, item: &ItemStart) -> bool {
        matches!(
            &self.tree.nodes[entry.id].kind,
            NodeKind::List { list_type, .. } if list_type.same_list(&item.list_type)
        )
    }

    /// Opens an item, and its list if needed; `cursor` is after the marker.
    fn open_item(
        &mut self,
        item: ItemStart,
        start: usize,
        cursor: &Cursor<'_>,
    ) -> Result<(), Error> {
        let number = cursor.line.number;
        if !self.joins(self.tip(), &item) {
            let kind = NodeKind::List {
                list_type: item.list_type,
                tight: true,
            };
            let id = self.add(kind, start, number)?;
            self.open.push(Open {
                id,
                state: State::List,
            });
        }
        let list = self.tip().id;
        let id = self.tree.add(list, NodeKind::ListItem, start, number)?;
        self.tree.extend(id, marker_end(cursor), number);
        self.open.push(Open {
            id,
            state: State::Item {
                offset: item.offset,
                has_child: false,
            },
        });
        Ok(())
    }

    /// The innermost container for a block that is no list item; closes an
    /// open list.
    fn container(&mut self) -> Result<NodeId, Error> {
        if matches!(self.tip().state, State::List) {
            self.close_to(self.open.len() - 1)?;
        }
        let top = self.open.len() - 1;
        if let State::Item { has_child, .. } = &mut self.open[top].state {
            *has_child = true;
        }
        Ok(self.open[top].id)
    }

    fn add(&mut self, kind: NodeKind, start: usize, line: usize) -> Result<NodeId, Error> {
        let parent = self.container()?;
        self.tree.add(parent, kind, start, line)
    }

    /// Ends a leaf block that is never open.
    fn finish_leaf(&mut self, id: NodeId, end: usize, line: usize) {
        self.tree.extend(id, end, line);
        self.tree.cover(self.tip().id, id);
    }

    /// Closes blocks until `length` stack entries remain.
    fn close_to(&mut self, length: usize) -> Result<(), Error> {
        while self.open.len() > length {
            step(1);
            let Open { id, state } = self.tip();
            self.open.pop();
            match state {
                State::Paragraph => {
                    let paragraph = mem::take(&mut self.paragraph);
                    let first = self.take_definitions(id, &paragraph)?;
                    let rest = first..paragraph.lines.len();
                    if !rest.is_empty() {
                        self.add_text(id, NodeKind::Paragraph, &paragraph, rest)?;
                    }
                    continue;
                }
                State::Indented { lines } => {
                    let node = &mut self.tree.nodes[id];
                    node.lines.truncate(lines);
                    let end = node.lines[lines - 1].ending.end;
                    let last = self.tree.first_line(id) + lines - 1;
                    self.tree.extend(id, end, last);
                }
                State::List => containers::finish_list(&mut self.tree, id),
                _ => {}
            }
            self.tree.cover(self.tip().id, id);
        }
        Ok(())
    }

    /// Turns the open paragraph into a heading if the line underlines it,
    /// which a lazy line never does. If the paragraph holds definitions only,
    /// closes it and leaves the line to other blocks.
    fn start_setext(&mut self, matched: usize, cursor: &Cursor<'_>) -> Result<bool, Error> {
        if !self.in_paragraph() || matched + 1 != self.open.len() {
            return Ok(false);
        }
        let Some(level) = leaves::setext_underline(cursor.after_indent()) else {
            return Ok(false);
        };
        let parent = self.tip().id;
        self.open.pop();
        let paragraph = mem::take(&mut self.paragraph);
        let first = self.take_definitions(parent, &paragraph)?;
        let rest = first..paragraph.lines.len();
        if rest.is_empty() {
            return Ok(false);
        }
        let id = self.add_text(parent, NodeKind::Heading { level }, &paragraph, rest)?;
        self.finish_leaf(id, cursor.line.end, cursor.line.number);
        Ok(true)
    }

    /// Turns the last line of the open paragraph into a table's header if the
    /// line, which begins no other block, is its delimiter row. If the
    /// paragraph holds definitions only, closes it.
    fn start_table(&mut self, cursor: &Cursor<'_>) -> Result<bool, Error> {
        if !self.tables || cursor.indent() > 3 {
            return Ok(false);
        }
        let row = cursor.next_offset()..cursor.line.end;
        let Some(alignments) = tables::delimiter_row(self.source, row) else {
            return Ok(false);
        };
        let last = self.paragraph.lines.len() - 1;
        let header = self.paragraph.trimmed(last);
        // A row that is only a pipe has no cell.
        if alignments.is_empty()
            || self.paragraph.marks[last].lazy
            || tables::cells(self.source, header.text.clone()).count() != alignments.len()
        {
            return Ok(false);
        }
        let parent = self.tip().id;
        self.open.pop();
        let paragraph = mem::take(&mut self.paragraph);
        let first = self.take_definitions(parent, &paragraph)?;
        if first > last {
            return Ok(false);
        }
        if first < last {
            self.add_text(parent, NodeKind::Paragraph, &paragraph, first..last)?;
        }
        let id = self.tree.add(
            parent,
            NodeKind::Table { alignments },
            header.text.start,
            paragraph.marks[last].number,
        )?;
        self.tree.nodes[id].lines.push(header);
        self.tree.extend(id, cursor.line.end, cursor.line.number);
        self.open.push(Open {
            id,
            state: State::Table,
        });
        Ok(true)
    }

    /// Adds the definitions that the paragraph begins with and returns the
    /// number of lines they take.
    fn take_definitions(&mut self, parent: NodeId, paragraph: &Paragraph) -> Result<usize, Error> {
        let Paragraph { lines, marks } = paragraph;
        let source = self.source;
        let bracket = |i: usize| {
            marks
                .get(i)
                .is_some_and(|mark| mark.indent <= 3 && source.as_bytes()[mark.first] == b'[')
        };
        if !bracket(0) {
            return Ok(0);
        }
        self.content.read_text(source, lines);
        let text = self.content.text(source);
        let (mut first, mut at) = (0, 0);
        while bracket(first) {
            let Some(found) = definitions::parse(text, at) else {
                break;
            };
            let used = slice(text, at..found.end);
            step(used.len());
            let last = first + used.matches('\n').count();
            // The node's own text begins at `at`.
            let own = |range: &Range<usize>| range.start - at..range.end - at;
            let kind = NodeKind::Definition {
                label: own(&found.label),
                destination: own(&found.destination),
                title: found.title.as_ref().map(own),
            };
            let label = normalize(slice(text, found.label));
            let Mark {
                first: start,
                number,
                ..
            } = marks[first];
            let id = self
                .tree
                .add_definition(parent, kind, label, start, number)?;
            self.tree.nodes[id].lines = lines[first..=last].to_vec();
            self.tree
                .extend(id, lines[last].text.end, marks[last].number);
            self.tree.cover(parent, id);
            first = last + 1;
            at = found.end + 1;
        }
        Ok(first)
    }

    /// Adds a block over the paragraph lines `used`, which are not empty.
    fn add_text(
        &mut self,
        parent: NodeId,
        kind: NodeKind,
        paragraph: &Paragraph,
        used: Range<usize>,
    ) -> Result<NodeId, Error> {
        let last = used.end - 1;
        let Mark {
            first: start,
            number,
            ..
        } = paragraph.marks[used.start];
        let id = self.tree.add(parent, kind, start, number)?;
        let text = paragraph.trimmed(last).text;
        let trimmed = slice(self.source, text.clone()).trim_end_matches(is_space_or_tab);
        self.tree.nodes[id].lines = used.map(|i| paragraph.trimmed(i)).collect();
        self.tree
            .extend(id, text.start + trimmed.len(), paragraph.marks[last].number);
        self.tree.cover(parent, id);
        Ok(id)
    }
}

/// How far a marker reaches: to the end of its line's text if nothing follows
/// it. Otherwise the block after it sets the end.
fn marker_end(cursor: &Cursor<'_>) -> usize {
    if cursor.is_blank() {
        cursor.line.end
    } else {
        0
    }
}
