// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Events in, text out.

use crate::nest::{COMPACT, EXPLICIT, FILLED, FLOW, INDENTED, MAPPING, Nest, VALUE};
use crate::scalar::{Place, Scalar};
use crate::{Error, Event, Kind, Layout, Properties, Style, spell};
use alloc::string::String;
use core::ops::Range;
use thin_rust_allocation::{Memory, OrderedTable, Resident, StorageError};

/// Spaces in one indentation step.
const STEP: usize = 2;
/// An implicit key has at most this many characters [154, 155].
const KEY_CHARS: usize = 1024;
/// A scalar with more bytes than this is an explicit key in a block mapping. The grammar
/// admits more. The limit keeps the bytes of documents that the `PurRDF` writer wrote.
const BLOCK_KEY_BYTES: usize = 128;
/// What an anchor costs under [`Limits::retained`] besides its name.
const ANCHOR_COST: u64 = 16;

/// The limits of a [`Writer`]. A count equal to its limit is accepted.
/// The type has no `Default`, so a caller states each field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Bytes written for the whole stream, drained bytes included.
    pub output: u64,
    /// Collections open at the same time.
    pub depth: u64,
    /// For the anchors of one document, the bytes of each distinct name plus 16.
    pub retained: u64,
}

/// Storage that one [`Writer`] after another uses. It keeps its capacity, also after
/// a refusal.
#[derive(Debug, Default)]
pub struct Workspace {
    nest: Nest,
    /// The anchor names of the document, one after the other.
    names: String,
    anchors: OrderedTable<Range<usize>, ()>,
}

impl Workspace {
    /// Bytes of heap capacity, whether in use or not.
    #[must_use]
    pub fn retained_bytes(&self) -> usize {
        // An allocated layout has a size.
        self.nest.heap_bytes()
            + self.names.capacity()
            + self.anchors.storage_bytes().unwrap_or_default()
    }

    /// Give back all storage. The next document that needs some allocates again.
    pub fn release(&mut self) {
        *self = Self::default();
    }

    fn clear(&mut self) {
        self.nest.clear();
        self.forget_anchors();
    }

    fn forget_anchors(&mut self) {
        self.names.clear();
        self.anchors.clear();
    }

    fn knows(&self, name: &str) -> bool {
        let names = self.names.as_bytes();
        self.anchors
            .get_key_value_by(|known| name.as_bytes().cmp(&names[known.clone()]))
            .is_some()
    }

    /// Keep an anchor name that is not known yet.
    fn keep(&mut self, name: &str) -> Result<(), StorageError> {
        self.names
            .try_reserve(name.len())
            .map_err(|_cause| StorageError::AllocationFailed)?;
        let start = self.names.len();
        self.names.push_str(name);
        let names = self.names.as_bytes();
        let held = self.anchors.storage_bytes()?;
        self.anchors
            .prepare_insert(
                start..names.len(),
                &mut Memory::resume(&mut Resident, held),
                |a, b| Ok::<_, StorageError>(names[a.clone()].cmp(&names[b.clone()])),
            )?
            .publish(());
        Ok(())
    }
}

/// Write one YAML stream at the end of a string.
///
/// The first refusal restores the string to its length at [`Writer::new`], and every
/// later call gives the same error. Dropping a writer before [`Writer::finish`] also
/// restores the string. Bytes that [`Writer::drain`] has sent cannot be recalled.
///
/// ```
/// use thin_rust_yaml::{Event, Layout, Limits, Properties, Style, Workspace, Writer};
///
/// let none = Properties::default();
/// let text = |value| Event::Scalar { properties: none, value, style: Style::Text };
/// let limits = Limits { output: 1024, depth: 8, retained: 0 };
/// let (mut out, mut workspace) = (String::new(), Workspace::default());
/// let mut writer = Writer::new(&mut out, limits, &mut workspace);
/// writer.event(&Event::DocumentStart { explicit: false })?;
/// writer.event(&Event::MappingStart { properties: none, layout: Layout::Auto })?;
/// writer.event(&text("answer"))?;
/// writer.event(&text("yes"))?;
/// writer.event(&Event::MappingEnd)?;
/// writer.event(&Event::DocumentEnd { explicit: false })?;
/// writer.finish()?;
/// assert_eq!(out, "answer: 'yes'\n");
/// # Ok::<(), thin_rust_yaml::Error>(())
/// ```
#[derive(Debug)]
pub struct Writer<'w> {
    out: &'w mut String,
    limits: Limits,
    workspace: &'w mut Workspace,
    /// The length of `out` that a refusal restores.
    start: usize,
    drained: u64,
    retained: u64,
    stage: Stage,
    /// A document has begun before, so the next one needs a marker.
    later: bool,
    /// The last token needs white space before the next one on its line.
    gap: bool,
    /// Where the entries of the innermost block collection begin.
    column: usize,
    failure: Option<Error>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    /// Between documents.
    Stream,
    /// Before the root of a document that has its marker.
    Root,
    /// Before the root of a document without a marker. An empty root needs one.
    BareRoot,
    /// Inside the root collection.
    Inside,
    /// After the root.
    End,
}

/// The part that a node has in its parent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    Root,
    Item,
    Key,
    /// A value that follows `:` on the line of its key.
    Value,
    /// A value of a block entry that began with `?`.
    ExplicitValue,
}

impl<'w> Writer<'w> {
    /// Append one stream to `out` under `limits`, with the storage of `workspace`.
    #[must_use]
    pub fn new(out: &'w mut String, limits: Limits, workspace: &'w mut Workspace) -> Self {
        workspace.clear();
        Self {
            start: out.len(),
            out,
            limits,
            workspace,
            drained: 0,
            retained: 0,
            stage: Stage::Stream,
            later: false,
            gap: false,
            column: 0,
            failure: None,
        }
    }

    /// Bytes written since [`Writer::new`], drained bytes included.
    #[must_use]
    pub fn written(&self) -> u64 {
        self.drained + (self.out.len() - self.start) as u64
    }

    /// Lend the pending bytes to `send`, then reuse their place. The text that was in the
    /// string before this writer stays there. After a refusal nothing is pending.
    ///
    /// # Errors
    ///
    /// The error of `send`. The pending bytes stay for a retry, which gets all of them.
    pub fn drain<E>(&mut self, send: impl FnOnce(&str) -> Result<(), E>) -> Result<(), E> {
        match self.out.get(self.start..) {
            Some(pending) if !pending.is_empty() => {
                send(pending)?;
                self.drained += pending.len() as u64;
                self.out.truncate(self.start);
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// End the stream. A stream without documents is empty and complete.
    ///
    /// # Errors
    ///
    /// The earlier refusal, or [`Kind::Incomplete`] inside a document.
    pub fn finish(mut self) -> Result<(), Error> {
        if let Some(failure) = self.failure {
            return Err(failure);
        }
        if self.stage != Stage::Stream {
            return Err(Error {
                kind: Kind::Incomplete,
                offset: self.written(),
            });
        }
        // The text is complete, so the drop has nothing to remove.
        self.start = self.out.len();
        Ok(())
    }

    /// Write one event.
    ///
    /// # Errors
    ///
    /// The first refusal, which each later call gives again: an event out of order, a
    /// style, layout, tag, anchor or alias that cannot be written, a limit, or storage
    /// that the allocator refuses.
    pub fn event(&mut self, event: &Event<'_>) -> Result<(), Error> {
        if let Some(failure) = self.failure {
            return Err(failure);
        }
        let offset = self.written();
        self.accept(event).map_err(|kind| {
            let failure = Error { kind, offset };
            self.failure = Some(failure);
            self.out.truncate(self.start);
            failure
        })
    }

    fn accept(&mut self, event: &Event<'_>) -> Result<(), Kind> {
        match *event {
            Event::DocumentStart { explicit } => self.start_document(explicit),
            Event::DocumentEnd { explicit } => self.end_document(explicit),
            Event::SequenceStart { properties, layout } => self.open(0, properties, layout),
            Event::MappingStart { properties, layout } => self.open(MAPPING, properties, layout),
            Event::SequenceEnd => self.close(0),
            Event::MappingEnd => self.close(MAPPING),
            Event::Scalar {
                properties,
                value,
                style,
            } => self.scalar(properties, value, style),
            Event::Alias(name) => self.alias(name),
        }
    }

    fn start_document(&mut self, explicit: bool) -> Result<(), Kind> {
        if self.stage != Stage::Stream {
            return Err(Kind::Order);
        }
        self.workspace.forget_anchors();
        self.retained = 0;
        if explicit || self.later {
            self.push("---\n")?;
            self.stage = Stage::Root;
        } else {
            self.stage = Stage::BareRoot;
        }
        self.later = true;
        Ok(())
    }

    fn end_document(&mut self, explicit: bool) -> Result<(), Kind> {
        if self.stage != Stage::End {
            return Err(Kind::Order);
        }
        self.stage = Stage::Stream;
        if explicit {
            self.push("...\n")?;
        }
        Ok(())
    }

    fn open(&mut self, kind: u8, properties: Properties<'_>, layout: Layout) -> Result<(), Kind> {
        let role = self.role()?;
        let within = self.has(FLOW);
        if within && layout == Layout::Block {
            return Err(Kind::Layout);
        }
        if self.workspace.nest.len() as u64 >= self.limits.depth {
            return Err(Kind::Depth(self.limits.depth));
        }
        // The end of a collection is unknown here, so as a key it gets a `?`.
        self.begin(role, true)?;
        self.properties(properties)?;
        let level = if within || layout == Layout::Flow {
            self.content(if kind == MAPPING { "{" } else { "[" })?;
            kind | FLOW
        } else {
            let mut level = kind;
            // Without properties a collection may begin on the line of an indicator [185].
            // After an implicit key it may not.
            if is_bare(properties) && role != Role::Value {
                level |= COMPACT;
            }
            // A sequence may stand at the column of its key [201].
            if role != Role::Root && (role != Role::Value || kind == MAPPING) {
                level |= INDENTED;
            }
            level
        };
        self.workspace
            .nest
            .push(level)
            .map_err(|_cause| Kind::Allocation)?;
        if level & INDENTED != 0 {
            self.column += STEP;
        }
        self.stage = Stage::Inside;
        Ok(())
    }

    fn close(&mut self, kind: u8) -> Result<(), Kind> {
        let top = self.workspace.nest.top;
        if self.stage != Stage::Inside || top & MAPPING != kind || top & VALUE != 0 {
            return Err(Kind::Order);
        }
        if top & INDENTED != 0 {
            self.column -= STEP;
        }
        self.workspace.nest.pop();
        if top & FLOW != 0 {
            self.gap = false;
            self.push(if kind == MAPPING { "}" } else { "]" })?;
        } else if top & FILLED == 0 {
            self.content(if kind == MAPPING { "{}" } else { "[]" })?;
        } else {
            return self.end(false);
        }
        self.end(true)
    }

    fn alias(&mut self, name: &str) -> Result<(), Kind> {
        let role = self.role()?;
        if !self.workspace.knows(name) {
            return Err(Kind::Alias);
        }
        // The `*` and the space before the `:` count too.
        let chars = 2 + name.chars().count();
        self.begin(role, chars > KEY_CHARS)?;
        self.content("*")?;
        self.push(name)?;
        // A `:` right after the name would belong to it.
        self.gap = role == Role::Key;
        self.end(true)
    }

    fn scalar(
        &mut self,
        properties: Properties<'_>,
        value: &str,
        style: Style,
    ) -> Result<(), Kind> {
        let role = self.role()?;
        if style == Style::Plain && value.is_empty() {
            return self.empty_node(role, properties);
        }
        let place = Place {
            flow: self.has(FLOW),
            key: role == Role::Key,
            root: role == Role::Root,
        };
        let scalar = Scalar::new(value);
        let style = if style == Style::Text {
            scalar.choose(place)
        } else if scalar.admits(style, place) {
            style
        } else {
            return Err(Kind::Style);
        };
        let explicit = place.key && !is_implicit(scalar, style, properties, place.flow);
        self.begin(role, explicit)?;
        self.properties(properties)?;
        match style {
            Style::Literal | Style::Folded => {
                self.block_scalar(scalar, style, place.root)?;
                return self.end(false);
            }
            Style::DoubleQuoted => self.double_quoted(value)?,
            Style::SingleQuoted => self.single_quoted(value)?,
            Style::Plain | Style::Text => {
                self.content("")?;
                self.folded_breaks(value)?;
            }
        }
        self.end(true)
    }

    /// A node without content (7.2).
    fn empty_node(&mut self, role: Role, properties: Properties<'_>) -> Result<(), Kind> {
        let flow = self.has(FLOW);
        let bare = is_bare(properties);
        if bare && role == Role::Root {
            if self.stage == Stage::BareRoot {
                self.push("---\n")?;
            }
            return self.end(false);
        }
        if bare && flow && role == Role::Item {
            return Err(Kind::Style);
        }
        self.begin(role, bare || property_chars(properties) > KEY_CHARS)?;
        self.properties(properties)?;
        if bare && flow && role == Role::Value {
            self.content("")?;
        }
        self.end(true)
    }

    fn has(&self, flag: u8) -> bool {
        self.workspace.nest.top & flag != 0
    }

    fn role(&self) -> Result<Role, Kind> {
        match self.stage {
            Stage::Stream | Stage::End => Err(Kind::Order),
            Stage::Root | Stage::BareRoot => Ok(Role::Root),
            Stage::Inside if !self.has(MAPPING) => Ok(Role::Item),
            Stage::Inside if !self.has(VALUE) => Ok(Role::Key),
            Stage::Inside if self.has(EXPLICIT) => Ok(Role::ExplicitValue),
            Stage::Inside => Ok(Role::Value),
        }
    }

    /// Write what stands before a node in its parent. A key with `explicit` gets a `?`.
    fn begin(&mut self, role: Role, explicit: bool) -> Result<(), Kind> {
        let flow = self.has(FLOW);
        match role {
            Role::Root | Role::Value => return Ok(()),
            Role::ExplicitValue => {
                self.indent(self.column)?;
                self.push(":")?;
                self.gap = true;
                return Ok(());
            }
            Role::Item | Role::Key => {}
        }
        if flow {
            if self.has(FILLED) {
                self.push(", ")?;
            }
        } else if self.has(FILLED) {
            self.indent(self.column)?;
        } else if self.has(COMPACT) {
            self.content("")?;
        } else {
            self.push("\n")?;
            self.indent(self.column)?;
        }
        self.gap = false;
        self.workspace.nest.top |= FILLED;
        if role == Role::Key && explicit {
            self.push("?")?;
            self.gap = true;
            if !flow {
                self.workspace.nest.top |= EXPLICIT;
            }
        } else if role == Role::Item && !flow {
            self.push("-")?;
            self.gap = true;
        }
        Ok(())
    }

    /// Write what stands after a node in its parent. `open` tells that the line of the
    /// node has no break yet.
    fn end(&mut self, open: bool) -> Result<(), Kind> {
        if self.workspace.nest.len() == 0 {
            self.stage = Stage::End;
        } else if self.has(MAPPING) && !self.has(VALUE) {
            self.workspace.nest.top |= VALUE;
            if !self.has(EXPLICIT) {
                self.content(":")?;
                self.gap = true;
                return Ok(());
            }
        } else {
            self.workspace.nest.top &= !(VALUE | EXPLICIT);
        }
        if open && !self.has(FLOW) {
            self.push("\n")?;
            self.gap = false;
        }
        Ok(())
    }

    fn properties(&mut self, properties: Properties<'_>) -> Result<(), Kind> {
        if let Some(name) = properties.anchor {
            if !spell::is_anchor(name) {
                return Err(Kind::Anchor);
            }
            self.keep_anchor(name)?;
            self.content("&")?;
            self.push(name)?;
            self.gap = true;
        }
        if let Some(tag) = properties.tag {
            let [before, tag, after] = spell::tag(tag).ok_or(Kind::Tag)?;
            self.content(before)?;
            self.push(tag)?;
            self.push(after)?;
            self.gap = true;
        }
        Ok(())
    }

    fn keep_anchor(&mut self, name: &str) -> Result<(), Kind> {
        if self.workspace.knows(name) {
            return Ok(());
        }
        let retained = self
            .retained
            .saturating_add(name.len() as u64)
            .saturating_add(ANCHOR_COST);
        if retained > self.limits.retained {
            return Err(Kind::Retained(self.limits.retained));
        }
        self.workspace
            .keep(name)
            .map_err(|_cause| Kind::Allocation)?;
        self.retained = retained;
        Ok(())
    }

    fn double_quoted(&mut self, value: &str) -> Result<(), Kind> {
        self.content("\"")?;
        let mut rest = value;
        loop {
            let (plain, escape) = spell::next_escape(rest);
            self.push(plain)?;
            let Some((escape, after)) = escape else {
                break;
            };
            self.push(escape.as_str())?;
            rest = after;
        }
        self.push("\"")
    }

    fn single_quoted(&mut self, value: &str) -> Result<(), Kind> {
        self.content("'")?;
        let mut parts = value.split('\'');
        self.folded_breaks(parts.next().unwrap_or_default())?;
        for part in parts {
            self.push("''")?;
            self.folded_breaks(part)?;
        }
        self.push("'")
    }

    /// Write text in a flow scalar. A reader drops the first line break of a run (6.5),
    /// so each run gets one more.
    fn folded_breaks(&mut self, text: &str) -> Result<(), Kind> {
        let indent = self.column + STEP;
        let mut lines = text.split('\n');
        self.push(lines.next().unwrap_or_default())?;
        let mut in_run = false;
        for line in lines {
            self.push(if in_run { "\n" } else { "\n\n" })?;
            in_run = line.is_empty();
            if !in_run {
                self.indent(indent)?;
                self.push(line)?;
            }
        }
        if in_run {
            self.indent(indent)?;
        }
        Ok(())
    }

    /// Write a literal or a folded scalar with its final line break [170, 174].
    fn block_scalar(&mut self, scalar: Scalar<'_>, style: Style, root: bool) -> Result<(), Kind> {
        let indent = self.column + STEP;
        let folded = style == Style::Folded;
        let body = scalar.text.trim_end_matches('\n');
        let breaks = scalar.text.len() - body.len();
        self.content(if folded { ">" } else { "|" })?;
        if scalar.has_indicator(root) {
            self.push("2")?;
        }
        self.push(match breaks {
            0 => "-",
            1 if !body.is_empty() => "",
            _ => "+",
        })?;
        self.push("\n")?;
        // The final break of the last line counts as one of the breaks.
        let mut left = breaks;
        if !body.is_empty() {
            left = left.saturating_sub(1);
            let mut after_text = false;
            for line in body.split('\n') {
                if !line.is_empty() {
                    // A reader folds the breaks between two lines that begin with text [176].
                    let is_text = !line.starts_with([' ', '\t']);
                    if folded && after_text && is_text {
                        self.push("\n")?;
                    }
                    after_text = is_text;
                    self.indent(indent)?;
                    self.push(line)?;
                }
                self.push("\n")?;
            }
        }
        for _ in 0..left {
            self.push("\n")?;
        }
        self.gap = false;
        Ok(())
    }

    /// Write the first text of a token, after white space if the line needs it.
    fn content(&mut self, text: &str) -> Result<(), Kind> {
        if self.gap {
            self.push(" ")?;
            self.gap = false;
        }
        self.push(text)
    }

    fn indent(&mut self, columns: usize) -> Result<(), Kind> {
        const SPACES: &str = "                                ";
        self.reserve(columns)?;
        let mut left = columns;
        while left > 0 {
            let part = SPACES.get(..left).unwrap_or(SPACES);
            self.out.push_str(part);
            left -= part.len();
        }
        Ok(())
    }

    fn push(&mut self, text: &str) -> Result<(), Kind> {
        self.reserve(text.len())?;
        self.out.push_str(text);
        Ok(())
    }

    fn reserve(&mut self, bytes: usize) -> Result<(), Kind> {
        if bytes as u64 > self.limits.output - self.written() {
            return Err(Kind::Output(self.limits.output));
        }
        self.out
            .try_reserve(bytes)
            .map_err(|_cause| Kind::Allocation)
    }
}

impl Drop for Writer<'_> {
    fn drop(&mut self) {
        self.out.truncate(self.start);
    }
}

fn is_bare(properties: Properties<'_>) -> bool {
    properties == Properties::default()
}

/// Whether the key fits the restrictions of an implicit key: one line, and at most 1024
/// characters up to its `:`. In a block mapping the value itself also has one line and at
/// most [`BLOCK_KEY_BYTES`].
fn is_implicit(scalar: Scalar<'_>, style: Style, properties: Properties<'_>, flow: bool) -> bool {
    let value = scalar.text;
    if !flow && (scalar.has_break() || value.len() > BLOCK_KEY_BYTES) {
        return false;
    }
    let chars = match style {
        Style::Literal | Style::Folded => return false,
        Style::DoubleQuoted => 2 + spell::escaped_chars(value),
        _ if scalar.has_break() => return false,
        Style::SingleQuoted => 2 + value.chars().count() + value.matches('\'').count(),
        Style::Plain | Style::Text => value.chars().count(),
    };
    property_chars(properties) + chars <= KEY_CHARS
}

/// The characters of the properties with the white space after each.
fn property_chars(properties: Properties<'_>) -> usize {
    let anchor = properties.anchor.map_or(0, |name| name.chars().count() + 2);
    let tag = properties.tag.and_then(spell::tag);
    anchor
        + tag.map_or(0, |parts| {
            parts.iter().map(|part| part.len()).sum::<usize>() + 1
        })
}
