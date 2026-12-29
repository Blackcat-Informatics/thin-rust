// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The events of a document.

use core::ops::Range;

/// One part of a document.
///
/// The range of an event is never empty, and the ranges of the events cover the
/// source once, in order. Every range in the [`EventKind`] is a range of the
/// source too, and may be empty.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    /// The bytes that the event covers.
    pub range: Range<usize>,
    /// What the bytes are.
    pub kind: EventKind,
}

/// What the bytes of an [`Event`] are.
///
/// Some events stand for a whole line and cover it with its ending. The others
/// cover one part of a line. A part at the start of a line, such as the stars of a
/// heading or the bullet of a list item, covers the indentation before it and the
/// spaces and tabs after it. A link, a citation, a timestamp and a tag cover their
/// own bytes alone. [`EventKind::Text`] covers what is left, line endings included.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum EventKind {
    /// The byte order mark at the start of the source.
    ByteOrderMark,
    /// The stars of a heading and the blanks after them.
    Heading {
        /// The number of stars.
        level: usize,
        /// The index of the event of the parent heading, which is the nearest
        /// preceding open heading with fewer stars.
        parent: Option<usize>,
        /// The title, without the task word, the priority cookie, the tags and
        /// the blanks around it. The events that follow cover it.
        title: Range<usize>,
    },
    /// The task word of a heading.
    TaskWord {
        /// The word.
        word: Range<usize>,
    },
    /// The priority cookie of a heading, such as `[#A]`.
    Priority {
        /// The letter or the number.
        value: Range<usize>,
    },
    /// One tag of a heading with its closing colon. The first one has the opening
    /// colon too.
    Tag {
        /// The name, which can be empty.
        name: Range<usize>,
    },
    /// The keyword of a planning line with its colon.
    Planning {
        /// Which keyword.
        keyword: Planning,
    },
    /// A directive line, such as `#+name: value`.
    Directive {
        /// The name between `#+` and the first colon.
        name: Range<usize>,
        /// What follows the colon, without the blanks around it.
        value: Range<usize>,
    },
    /// A comment line.
    Comment {
        /// What follows the hash and its space.
        text: Range<usize>,
    },
    /// The first line of a generic drawer.
    DrawerStart {
        /// The name between the colons.
        name: Range<usize>,
    },
    /// The first line of a property drawer.
    PropertyDrawerStart {
        /// The name between the colons, `PROPERTIES` in any letter case.
        name: Range<usize>,
    },
    /// A line of a property drawer.
    Property {
        /// The key, between the first and the last colon of the first word.
        name: Range<usize>,
        /// What follows, without the blanks around it.
        value: Range<usize>,
    },
    /// The end line of a drawer or a property drawer.
    DrawerEnd,
    /// The first line of a dynamic block.
    DynamicBlockStart {
        /// What follows `#+begin:`, without the blanks around it.
        parameters: Range<usize>,
    },
    /// The end line of a dynamic block.
    DynamicBlockEnd,
    /// The first line of a block.
    BlockStart {
        /// The name after `#+begin_`.
        name: Range<usize>,
        /// What follows the name, without the blanks around it.
        parameters: Range<usize>,
    },
    /// One line inside a block, which is not read.
    BlockLine,
    /// The end line of a block.
    BlockEnd,
    /// The bar that begins a table row. The events that follow cover the cells.
    TableRow,
    /// One line of a table.el table, which is not read.
    TableElLine,
    /// The bullet or the number of a list item.
    ListItem {
        /// `-`, `+`, `*` or a number with its period or parenthesis.
        bullet: Range<usize>,
    },
    /// The counter of a list item, such as `[@3]`.
    Counter {
        /// The number or the letter.
        value: Range<usize>,
    },
    /// The checkbox of a list item.
    Checkbox {
        /// What the box holds.
        state: Checkbox,
    },
    /// Bytes that are none of the other parts.
    Text,
    /// A bracket link.
    Link {
        /// The path.
        path: Range<usize>,
        /// The description, if the link has one. It is not read further.
        description: Option<Range<usize>>,
        /// Whether the path begins with `attachment:`.
        attachment: bool,
    },
    /// A citation, such as `[cite:@key]`.
    Citation,
    /// A timestamp. The date is not checked against a calendar.
    Timestamp {
        /// Whether it stands in angle brackets rather than square ones.
        active: bool,
        /// The first repeater, such as `+1w`.
        repeater: Option<Range<usize>>,
    },
}

/// The keyword of a planning line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Planning {
    /// `CLOSED`
    Closed,
    /// `DEADLINE`
    Deadline,
    /// `SCHEDULED`
    Scheduled,
}

/// What a checkbox holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Checkbox {
    /// `[ ]`
    Empty,
    /// `[-]`
    Partial,
    /// `[X]` or `[x]`
    Checked,
}
