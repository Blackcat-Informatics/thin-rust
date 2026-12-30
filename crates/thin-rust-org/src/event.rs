// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The events of a document.

use core::ops::Range;

/// One stretch of the source and what it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    /// The bytes that the event covers. It starts where the event before it ends.
    pub range: Range<usize>,
    /// What the bytes are.
    pub kind: EventKind,
}

/// What an [`Event`] covers.
///
/// An event of a whole line covers its indentation and its line ending too. Any
/// other event covers its own spelling only, and the blanks and line endings beside
/// it are [`Text`](Self::Text). Every range inside a kind is a range of the source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventKind {
    /// The byte order mark at the start of the source.
    ByteOrderMark,
    /// Bytes of one line that no other event covers.
    Text,
    /// The stars of a heading and the space after them.
    Heading {
        /// The number of stars.
        level: usize,
        /// The title, without the task word and the priority cookie before it, the
        /// tags after it and the blanks around it. Later events cover it.
        title: Range<usize>,
        /// The position, in the list of events, of the nearest heading before this
        /// one with fewer stars that no other heading closed.
        parent: Option<usize>,
    },
    /// The task word of a heading.
    TaskWord {
        /// The position of the word in the caller's list.
        index: usize,
    },
    /// The priority cookie of a heading.
    PriorityCookie(Priority),
    /// One tag of a heading, from its first colon. The last tag has the last colon too.
    Tag {
        /// The tag without colons. It can be empty.
        name: Range<usize>,
    },
    /// The keyword that starts the planning line of a heading, with its colon.
    Planning(PlanningKeyword),
    /// A whole line of `#+`, a name and a colon.
    Directive {
        /// The name between `#+` and the first colon.
        name: Range<usize>,
        /// What follows the colon, without the blanks around it.
        value: Range<usize>,
    },
    /// A whole comment line.
    Comment,
    /// The whole first line of a drawer whose lines are [`Property`](Self::Property)
    /// events.
    PropertyDrawer,
    /// One whole line of a property drawer.
    Property {
        /// The first word of the line, between its first and its last colon.
        name: Range<usize>,
        /// What follows the first word, without the blanks around it.
        value: Range<usize>,
    },
    /// The whole first line of any other drawer.
    Drawer {
        /// The name between the colons.
        name: Range<usize>,
    },
    /// The whole last line of a drawer of either kind.
    DrawerEnd,
    /// The whole first line of a block.
    BlockBegin {
        /// The name after `#+begin_`.
        name: Range<usize>,
        /// What follows the name, without the blanks around it.
        arguments: Range<usize>,
    },
    /// The whole first line of a dynamic block.
    DynamicBlockBegin {
        /// What follows `#+begin:`, without the blanks around it.
        arguments: Range<usize>,
    },
    /// All lines between the first and the last line of a block of either kind, as
    /// one event. An empty block has none.
    BlockBody,
    /// The whole last line of a block of either kind.
    BlockEnd,
    /// The first bar of a table row. The row continues to the end of the line.
    TableRow,
    /// A whole table line that starts with a bar and a dash.
    TableRule,
    /// All lines of a table.el table, as one event.
    TableEl,
    /// The bullet or the number of a list item.
    ListItem {
        /// Whether the item has a number.
        numbered: bool,
    },
    /// The counter of a list item.
    ListCounter {
        /// The digits as the source has them, `a` or `b`, without `@`. After `start:`
        /// it is `3`.
        value: Range<usize>,
    },
    /// The checkbox of a list item.
    Checkbox(Checkbox),
    /// A bracket link.
    Link {
        /// The path.
        path: Range<usize>,
        /// The description, which is never empty.
        description: Option<Range<usize>>,
    },
    /// A bracket link whose path starts with `attachment:`.
    AttachmentLink {
        /// The path after `attachment:`. It can be empty.
        path: Range<usize>,
        /// The description, which is never empty.
        description: Option<Range<usize>>,
    },
    /// A citation.
    Citation {
        /// The style between `cite/` and the colon.
        style: Option<Range<usize>>,
        /// What stands between the colon and the bracket.
        content: Range<usize>,
    },
    /// A date with an optional day word, time and repeater. The date is the ten bytes
    /// after the bracket.
    Timestamp {
        /// Whether the brackets are `<` and `>`.
        active: bool,
        /// The time, with its span.
        time: Option<Range<usize>>,
        /// The repeater.
        repeater: Option<Range<usize>>,
    },
}

/// The value of a priority cookie.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Priority {
    /// An ASCII letter, in the case of the source.
    Letter(char),
    /// A number from 0 to 64.
    Number(u8),
}

/// The keyword of a planning line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanningKeyword {
    /// `DEADLINE:`
    Deadline,
    /// `SCHEDULED:`
    Scheduled,
    /// `CLOSED:`
    Closed,
}

/// The state of a checkbox.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Checkbox {
    /// `[ ]`
    Unchecked,
    /// `[-]`
    Partial,
    /// `[X]`
    Checked,
}
