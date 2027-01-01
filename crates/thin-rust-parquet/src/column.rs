// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The values of one column of one row group, with their nulls and lists.

use core::iter::FusedIterator;

use crate::error::ParquetError;
use crate::limits::{MAX_DEPTH, Meter, Total, wide};
use crate::page::{Page, Shape};
use crate::schema::{Logical, Node};

/// One part of a column: a value, a null or an end of a list.
///
/// Each row of the row group is one part, or one list from its [`Event::Open`] to its
/// [`Event::Close`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event<'a> {
    /// A list or a map starts.
    Open,
    /// The innermost open list or map ends.
    Close,
    /// A field is null.
    Null {
        /// The position of the field in the path to the column, where 0 is a field of the
        /// schema and each list, map and group below it is one more.
        depth: usize,
    },
    /// A truth value.
    Boolean(bool),
    /// A 32-bit integer.
    Int32(i32),
    /// A 64-bit integer.
    Int64(i64),
    /// A 96-bit value.
    Int96([u8; 12]),
    /// A 32-bit floating-point number.
    Float(f32),
    /// A 64-bit floating-point number.
    Double(f64),
    /// Bytes of the file.
    Bytes(&'a [u8]),
    /// Text of the file, from a column of strings, enumeration names or JSON documents.
    Text(&'a str),
}

/// One field on the path from the schema to a column.
#[derive(Clone, Copy, Debug, Default)]
struct Step {
    /// The definition level from which the field is not null.
    present: u16,
    list: bool,
}

/// The path to a column, and the levels that its lists start at.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Path {
    steps: [Step; MAX_DEPTH],
    length: usize,
    /// The step of each list on the path, outermost first.
    lists: [usize; MAX_DEPTH],
}

impl Path {
    /// The path to the field at `node` among the records of the schema. Each field on it is
    /// a step of work.
    pub(crate) fn new(
        nodes: &[Node<'_>],
        node: usize,
        offset: usize,
        meter: &mut Meter,
    ) -> Result<Self, ParquetError> {
        // From the column to the schema. The depth of a schema is within `MAX_DEPTH`.
        let mut fields = [0; MAX_DEPTH];
        let mut length = 0;
        let mut next = Some(node);
        while let Some((index, field)) = next.zip(fields.get_mut(length)) {
            meter.charge(Total::Work, 1, offset)?;
            *field = index;
            length += 1;
            next = nodes.get(index).and_then(Node::parent);
        }
        let mut path = Self {
            steps: [Step::default(); MAX_DEPTH],
            length,
            lists: [0; MAX_DEPTH],
        };
        let (mut definition, mut lists) = (0_u16, path.lists.iter_mut());
        let fields = fields.iter().take(length).rev();
        for (at, (step, &index)) in path.steps.iter_mut().zip(fields).enumerate() {
            let Some(field) = nodes.get(index) else {
                continue;
            };
            definition += u16::from(field.nullable());
            *step = Step {
                present: definition,
                list: field.is_list(),
            };
            if step.list {
                definition += 1;
                if let Some(list) = lists.next() {
                    *list = at;
                }
            }
        }
        Ok(path)
    }
}

/// What the next call gives, after the parts of a slot that are already given.
#[derive(Clone, Copy, Debug)]
enum Pending {
    /// The next slot is to be taken.
    Slot,
    /// The slot has the level `definition`, and its parts from `step` are to be given.
    Step { step: usize, definition: u16 },
    /// An empty list is open and ends.
    Empty,
    /// The chunk is read or refused.
    End,
}

/// The parts of one column of one row group, in their order.
///
/// A caller can stop at any part. A refusal ends the parts.
#[derive(Debug)]
pub struct ColumnReader<'a, 'm> {
    /// The bytes of the pages that are not read yet.
    chunk: &'a [u8],
    offset: usize,
    shape: Shape,
    path: Path,
    logical: Option<Logical>,
    /// Whether the byte strings are text.
    text: bool,
    /// Whether the column is a field of the schema itself, so that each slot has one part.
    /// A column with lists has a step for the list and one for its value.
    flat: bool,
    meter: &'m mut Meter,
    page: Option<Page<'a>>,
    /// Whether the last page with slots held whole rows, so that the next one starts a row.
    whole_rows: bool,
    /// The slots that the pages not read yet hold.
    slots: u64,
    /// The rows that are not yet started.
    rows: u64,
    /// The open lists.
    open: usize,
    /// The lists that end before the slot that is taken is given.
    closing: usize,
    pending: Pending,
}

/// The parts of a column chunk from which a reader starts.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Start<'a> {
    pub(crate) chunk: &'a [u8],
    pub(crate) offset: usize,
    pub(crate) shape: Shape,
    pub(crate) path: Path,
    pub(crate) logical: Option<Logical>,
    pub(crate) slots: u64,
    pub(crate) rows: u64,
}

impl<'a, 'm> ColumnReader<'a, 'm> {
    pub(crate) const fn new(start: &Start<'a>, meter: &'m mut Meter) -> Self {
        Self {
            chunk: start.chunk,
            offset: start.offset,
            shape: start.shape,
            path: start.path,
            logical: start.logical,
            text: matches!(
                start.logical,
                Some(Logical::String | Logical::Enum | Logical::Json)
            ),
            flat: start.path.length == 1,
            meter,
            page: None,
            whole_rows: false,
            slots: start.slots,
            rows: start.rows,
            open: 0,
            closing: 0,
            pending: Pending::Slot,
        }
    }

    #[inline]
    fn part(&mut self) -> Result<Option<Event<'a>>, ParquetError> {
        loop {
            if self.closing > 0 {
                self.closing -= 1;
                return Ok(Some(Event::Close));
            }
            match self.pending {
                Pending::End => return Ok(None),
                Pending::Empty => {
                    self.pending = Pending::Slot;
                    return Ok(Some(Event::Close));
                }
                Pending::Step { step, definition } => return self.step(step, definition).map(Some),
                Pending::Slot => match self.slot()? {
                    // The lists that the slot ends are given first.
                    Some((step, definition)) if self.closing > 0 => {
                        self.pending = Pending::Step { step, definition };
                    }
                    Some((step, definition)) => return self.step(step, definition).map(Some),
                    None => self.pending = Pending::End,
                },
            }
        }
    }

    /// Takes the next slot, and gives the step at which it starts and its definition level.
    /// It gives `None` at the end of the chunk, after the lists that are still open are noted
    /// to end.
    fn slot(&mut self) -> Result<Option<(usize, u16)>, ParquetError> {
        let invalid = ParquetError::InvalidPage {
            offset: self.offset,
        };
        while self.page.is_none_or(|page| page.left == 0) {
            if let Some(page) = self.page.take() {
                page.finish()?;
            }
            // A page of no slots may follow the last one, and nothing else may.
            if self.slots == 0 && self.chunk.is_empty() {
                if self.rows != 0 {
                    return Err(invalid);
                }
                self.closing = core::mem::take(&mut self.open);
                return Ok(None);
            }
            let (mut page, rest) = Page::read(self.chunk, self.offset, self.shape, self.meter)?;
            self.offset += self.chunk.len() - rest.len();
            self.chunk = rest;
            self.slots = self.slots.checked_sub(page.left).ok_or(invalid)?;
            page.starts_row |= self.whole_rows;
            if page.left > 0 {
                self.whole_rows = page.whole_rows();
            }
            self.page = Some(page);
        }
        let shape = self.shape;
        let page = self.page.as_mut().ok_or(invalid)?;
        let (repetition, definition) = page.levels(shape)?;
        let repetition = usize::from(repetition);
        let step = if repetition == 0 {
            self.rows = self.rows.checked_sub(1).ok_or(invalid)?;
            self.closing = core::mem::take(&mut self.open);
            0
        } else {
            // The slot continues the list of its repetition level, so that list is open,
            // and the lists within it end.
            let within = self.open.checked_sub(repetition).ok_or(invalid)?;
            self.closing = within;
            self.open = repetition;
            let list = self.path.lists.get(repetition - 1).ok_or(invalid)?;
            let step = list + 1;
            // A slot that continues a list gives it an item.
            let present = self.path.steps.get(*list).ok_or(invalid)?.present;
            if definition <= present {
                return Err(invalid);
            }
            step
        };
        Ok(Some((step, definition)))
    }

    /// Gives the part of the field at `step` for a slot of the level `definition`.
    fn step(&mut self, step: usize, definition: u16) -> Result<Event<'a>, ParquetError> {
        let invalid = ParquetError::InvalidPage {
            offset: self.offset,
        };
        let mut step = step;
        loop {
            let field = self
                .path
                .steps
                .get(..self.path.length)
                .and_then(|steps| steps.get(step))
                .copied()
                .ok_or(invalid)?;
            if definition < field.present {
                self.pending = Pending::Slot;
                return Ok(Event::Null { depth: step });
            }
            if field.list {
                if definition == field.present {
                    self.pending = Pending::Empty;
                } else {
                    self.open += 1;
                    self.pending = Pending::Step {
                        step: step + 1,
                        definition,
                    };
                }
                return Ok(Event::Open);
            }
            if step + 1 == self.path.length {
                self.pending = Pending::Slot;
                return self.value();
            }
            step += 1;
        }
    }

    #[inline]
    fn value(&mut self) -> Result<Event<'a>, ParquetError> {
        let page = self.page.as_mut().ok_or(ParquetError::InvalidPage {
            offset: self.offset,
        })?;
        // A column of this type is always null.
        if self.logical == Some(Logical::Unknown) {
            return Err(ParquetError::InvalidPage {
                offset: page.offset,
            });
        }
        let value = page.value(self.shape.physical)?;
        let Event::Bytes(bytes) = value else {
            return Ok(value);
        };
        if !self.text {
            return Ok(value);
        }
        let offset = page.taken() - bytes.len();
        self.meter.charge(Total::Text, wide(bytes.len()), offset)?;
        self.meter.charge(Total::Work, wide(bytes.len()), offset)?;
        core::str::from_utf8(bytes)
            .map(Event::Text)
            .map_err(|_| ParquetError::InvalidText { offset })
    }
}

impl<'a> Iterator for ColumnReader<'a, '_> {
    type Item = Result<Event<'a>, ParquetError>;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        if self.flat
            && matches!(self.pending, Pending::Slot)
            && let Some(page) = &mut self.page
            && page.left > 0
        {
            let part = self.flat();
            if part.is_err() {
                self.pending = Pending::End;
            }
            return Some(part);
        }
        self.next_part()
    }
}

impl<'a> ColumnReader<'a, '_> {
    /// The part of the next slot of a column whose page has one, where the column is a field
    /// of the schema and holds no lists.
    #[inline]
    fn flat(&mut self) -> Result<Event<'a>, ParquetError> {
        let invalid = ParquetError::InvalidPage {
            offset: self.offset,
        };
        let page = self.page.as_mut().ok_or(invalid)?;
        let (_, definition) = page.levels(self.shape)?;
        self.rows = self.rows.checked_sub(1).ok_or(invalid)?;
        if definition < self.shape.definition {
            return Ok(Event::Null { depth: 0 });
        }
        self.value()
    }

    fn next_part(&mut self) -> Option<Result<Event<'a>, ParquetError>> {
        let part = self.part();
        if part.is_err() {
            self.pending = Pending::End;
            self.closing = 0;
        }
        part.transpose()
    }
}

impl FusedIterator for ColumnReader<'_, '_> {}
