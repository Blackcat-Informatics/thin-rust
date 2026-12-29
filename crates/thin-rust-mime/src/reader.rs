// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The walk over the entities of a message.

use thin_rust_byte_search::find_byte;

use crate::{ContentType, MimeError, Value, transfer_encoding};

/// The sizes that a [`Reader`] accepts. No limit has a default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// The most bytes in a message.
    pub message: usize,
    /// The most bytes in one line of a header section, without its CRLF.
    /// RFC 5322 forbids a sender more than 998 and advises a receiver to accept
    /// longer lines.
    pub header_line: usize,
    /// The most header fields in one entity.
    pub fields: usize,
}

/// Storage for one open entity that holds others. The caller lends a slice of
/// these to [`Reader::new`].
#[derive(Clone, Copy, Debug, Default)]
pub struct Open<'a> {
    /// The boundary of a multipart, and nothing for an enclosed message.
    boundary: Option<Value<'a>>,
    digest: bool,
}

/// What an entity is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EntityKind {
    /// The message itself, or the message in a `message/rfc822` body.
    Message,
    /// A part of a multipart.
    Part,
}

/// A header field as written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Field<'a> {
    raw: &'a [u8],
    name: usize,
    body: usize,
}

impl<'a> Field<'a> {
    /// The field name. Compare it without regard to letter case.
    #[must_use]
    pub fn name(&self) -> &'a [u8] {
        &self.raw[..self.name]
    }

    /// The bytes after the colon, with their folds and without the last CRLF.
    #[must_use]
    pub fn body(&self) -> &'a [u8] {
        &self.raw[self.body..self.raw.len() - 2]
    }

    /// The offset of [`body`](Self::body) in the field.
    #[must_use]
    pub const fn body_offset(&self) -> usize {
        self.body
    }

    /// All bytes of the field, its CRLF included.
    #[must_use]
    pub const fn raw(&self) -> &'a [u8] {
        self.raw
    }
}

/// One step of the walk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event<'a> {
    /// An entity begins with its header section.
    Start(EntityKind),
    /// A header field.
    Field(Field<'a>),
    /// The empty line between the header section and the content. An entity
    /// without one has no content.
    Separator(&'a [u8]),
    /// The bytes of a multipart before its first delimiter.
    Preamble(&'a [u8]),
    /// A delimiter line. The CRLF before it belongs to it, unless a field or a
    /// delimiter line before it already holds that CRLF. So does the CRLF after
    /// it unless it is a closing one.
    Delimiter {
        /// The bytes of the delimiter.
        raw: &'a [u8],
        /// Whether it closes its multipart.
        close: bool,
    },
    /// The content of an entity without parts, still in its transfer encoding.
    Body(&'a [u8]),
    /// The bytes of a multipart after its closing delimiter.
    Epilogue(&'a [u8]),
    /// The entity that began last and has not ended yet ends.
    End {
        /// Whether the entity is whole. It is false for a multipart whose
        /// closing delimiter is missing.
        complete: bool,
    },
}

impl<'a> Event<'a> {
    /// The bytes of the message that belong to this event. They are empty at the
    /// start and the end of an entity. Joined in order, they are the message.
    #[must_use]
    pub const fn raw(&self) -> &'a [u8] {
        match *self {
            Self::Start(_) | Self::End { .. } => &[],
            Self::Field(field) => field.raw,
            Self::Separator(raw)
            | Self::Preamble(raw)
            | Self::Delimiter { raw, .. }
            | Self::Body(raw)
            | Self::Epilogue(raw) => raw,
        }
    }
}

/// A delimiter line that ends the region before it.
#[derive(Clone, Copy, Debug)]
struct Delimiter {
    /// Where the region before it ends.
    start: usize,
    end: usize,
    /// The open entity whose boundary it has.
    level: usize,
    close: bool,
}

/// The end of a region: a delimiter, or the end of the message.
type Stop = Option<Delimiter>;

/// The two fields of a header section on which the structure depends, each with
/// its offset.
#[derive(Clone, Copy, Debug, Default)]
struct Header<'a> {
    fields: usize,
    content_type: Option<(usize, &'a [u8])>,
    encoding: Option<(usize, &'a [u8])>,
}

#[derive(Clone, Copy, Debug)]
enum State<'a> {
    Start(EntityKind),
    Header(Header<'a>),
    /// The bytes after the empty line.
    Content(Header<'a>),
    /// The bytes after the start of a multipart.
    Preamble,
    /// An entity without parts has ended.
    End(Stop),
    /// Entities end until the one that the stop belongs to is the last open one.
    Unwind(Stop),
    Epilogue,
    Done,
}

/// Walks a complete message and yields its [`Event`]s. After a refusal it
/// yields nothing.
#[derive(Debug)]
pub struct Reader<'a, 'open> {
    text: &'a [u8],
    limits: Limits,
    open: &'open mut [Open<'a>],
    depth: usize,
    at: usize,
    state: State<'a>,
}

impl<'a, 'open> Reader<'a, 'open> {
    /// A reader at the start of `message`.
    ///
    /// Each multipart and each `message/rfc822` entity that is open takes one
    /// element of `open`, so its length is the greatest nesting depth. What the
    /// elements hold beforehand does not matter.
    ///
    /// # Errors
    ///
    /// [`MimeError::MessageTooLong`] when the message exceeds its limit.
    pub const fn new(
        message: &'a [u8],
        limits: Limits,
        open: &'open mut [Open<'a>],
    ) -> Result<Self, MimeError> {
        if message.len() > limits.message {
            return Err(MimeError::MessageTooLong {
                length: message.len(),
                limit: limits.message,
            });
        }
        Ok(Self {
            text: message,
            limits,
            open,
            depth: 0,
            at: 0,
            state: State::Start(EntityKind::Message),
        })
    }

    /// The number of bytes that the events so far hold.
    #[must_use]
    pub const fn offset(&self) -> usize {
        self.at
    }

    /// Moves to `end` and returns the bytes passed.
    fn take(&mut self, end: usize) -> &'a [u8] {
        let raw = &self.text[self.at..end];
        self.at = end;
        raw
    }

    /// The offset of the next CRLF at or after `from`.
    fn line_end(&self, from: usize) -> Option<usize> {
        let mut at = from;
        loop {
            let feed = at + find_byte(&self.text[at..], b'\n')?;
            if feed > from && self.text[feed - 1] == b'\r' {
                return Some(feed - 1);
            }
            at = feed + 1;
        }
    }

    /// The delimiter on the line that starts at `line`, in a region that starts
    /// at `region`.
    fn delimiter_at(&self, line: usize, region: usize) -> Stop {
        let rest = self.text[line..].strip_prefix(b"--")?;
        // The longest boundary counts. No two open ones are equal.
        let mut found: Option<(usize, usize)> = None;
        for (level, open) in self.open[..self.depth].iter().enumerate() {
            let Some(boundary) = open.boundary else {
                continue;
            };
            if let Some(len) = prefix_len(rest, boundary)
                && found.is_none_or(|(_, longest)| len > longest)
            {
                found = Some((level, len));
            }
        }
        let (level, len) = found?;
        let close = rest[len..].starts_with(b"--");
        let end = match self.line_end(line + 2 + len) {
            // The CRLF after a closing line belongs to what follows it.
            Some(end) if close => end,
            Some(end) => end + 2,
            None => self.text.len(),
        };
        let attached = line >= region + 2 && self.text[..line].ends_with(b"\r\n");
        Some(Delimiter {
            start: if attached { line - 2 } else { line },
            end,
            level,
            close,
        })
    }

    /// The first delimiter in the region that starts here.
    fn next_delimiter(&self, at_line_start: bool) -> Stop {
        let region = self.at;
        let mut line = if at_line_start {
            region
        } else {
            self.line_end(region)? + 2
        };
        loop {
            if let Some(delimiter) = self.delimiter_at(line, region) {
                return Some(delimiter);
            }
            line = self.line_end(line)? + 2;
        }
    }

    /// Takes the region up to `stop`.
    fn region(&mut self, stop: Stop) -> &'a [u8] {
        self.take(stop.map_or(self.text.len(), |delimiter| delimiter.start))
    }

    /// Reads one step of a header section.
    fn header(&mut self, mut header: Header<'a>) -> Result<Option<Event<'a>>, MimeError> {
        let start = self.at;
        if start == self.text.len() {
            return self.without_content(header, None);
        }
        if let Some(delimiter) = self.delimiter_at(start, start) {
            return self.without_content(header, Some(delimiter));
        }
        if self.text[start..].starts_with(b"\r\n") {
            // The empty line may be the CRLF of an outer delimiter instead. It is
            // not when this entity is a multipart that begins with its own, longer
            // boundary.
            if let Some(delimiter) = self.delimiter_at(start + 2, start)
                && !self.begins_inside(header, delimiter)?
            {
                return self.without_content(header, Some(delimiter));
            }
            self.state = State::Content(header);
            return Ok(Some(Event::Separator(self.take(start + 2))));
        }
        if header.fields == self.limits.fields {
            return Err(MimeError::TooManyFields { offset: start });
        }
        header.fields += 1;
        let field = self.field(start)?;
        let slot = if field.name().eq_ignore_ascii_case(b"content-type") {
            Some(&mut header.content_type)
        } else if field
            .name()
            .eq_ignore_ascii_case(b"content-transfer-encoding")
        {
            Some(&mut header.encoding)
        } else {
            None
        };
        if let Some(slot) = slot {
            if slot.is_some() {
                return Err(MimeError::DuplicateField { offset: start });
            }
            *slot = Some((start, field.body()));
        }
        self.at = start + field.raw.len();
        self.state = State::Header(header);
        Ok(Some(Event::Field(field)))
    }

    /// Whether the line of `delimiter` is the first delimiter of the multipart
    /// that `header` describes, rather than one of an outer multipart.
    fn begins_inside(&self, header: Header<'a>, delimiter: Delimiter) -> Result<bool, MimeError> {
        let boundary = |open: Open<'a>| open.boundary;
        let Some(own) = self.container(header)?.and_then(boundary) else {
            return Ok(false);
        };
        // The line starts with a CRLF and two hyphens.
        let rest = &self.text[delimiter.start + 4..];
        let outer = self.open[delimiter.level].boundary;
        Ok(prefix_len(rest, own) > outer.and_then(|outer| prefix_len(rest, outer)))
    }

    /// Reads the field that starts at `start`.
    fn field(&self, start: usize) -> Result<Field<'a>, MimeError> {
        let rest = &self.text[start..];
        let skip = |from: usize, accept: fn(u8) -> bool| {
            rest[from..]
                .iter()
                .position(|&byte| !accept(byte))
                .map_or(rest.len(), |len| from + len)
        };
        let name = skip(0, |byte| byte.is_ascii_graphic() && byte != b':');
        // White space before the colon is obsolete syntax that a receiver takes.
        let colon = skip(name, |byte| matches!(byte, b' ' | b'\t'));
        if name == 0 || rest.get(colon) != Some(&b':') {
            let offset = start + if name == 0 { 0 } else { colon };
            return Err(MimeError::InvalidField { offset });
        }
        let mut line = start;
        loop {
            let end = self.line_end(line);
            if end.unwrap_or(self.text.len()) - line > self.limits.header_line {
                let offset = line + self.limits.header_line;
                return Err(MimeError::LineTooLong { offset });
            }
            let Some(end) = end else {
                let offset = self.text.len();
                return Err(MimeError::UnterminatedField { offset });
            };
            line = end + 2;
            if !matches!(self.text.get(line), Some(b' ' | b'\t')) {
                return Ok(Field {
                    raw: &self.text[start..line],
                    name,
                    body: colon + 1,
                });
            }
        }
    }

    /// Ends an entity whose header section has no empty line after it.
    fn without_content(
        &mut self,
        header: Header<'a>,
        stop: Stop,
    ) -> Result<Option<Event<'a>>, MimeError> {
        let whole = self
            .container(header)?
            .is_none_or(|open| open.boundary.is_none());
        self.state = State::Unwind(stop);
        Ok(Some(Event::End { complete: whole }))
    }

    /// What the entity holds other entities in, or nothing when it has no parts.
    fn container(&self, header: Header<'a>) -> Result<Option<Open<'a>>, MimeError> {
        let is = |name: &[u8], all: &[&str]| {
            all.iter()
                .any(|one| name.eq_ignore_ascii_case(one.as_bytes()))
        };
        // The offset of a field that says the content is encoded.
        let encoded = match header.encoding {
            None => None,
            Some((offset, body)) => {
                let name = transfer_encoding(body).unwrap_or_default();
                if is(name, &["7bit", "8bit", "binary"]) {
                    None
                } else if is(name, &["base64", "quoted-printable"]) {
                    Some(offset)
                } else {
                    // RFC 2045, section 6.4: with an encoding that is not
                    // recognized, the content is opaque.
                    return Ok(None);
                }
            }
        };
        let content_type = header
            .content_type
            .map(|(offset, body)| (offset, ContentType::parse(body)));
        let open = match content_type {
            // RFC 2045, section 5.2: a field with invalid syntax is plain text.
            Some((_, Err(_))) => None,
            Some((offset, Ok(kind))) if kind.is_multipart() => {
                let invalid = MimeError::InvalidBoundary { offset };
                let own = kind.boundary().ok_or(invalid)?;
                // RFC 2046, section 5.1.1: each nested multipart has another one.
                let mut outer = self.open[..self.depth]
                    .iter()
                    .filter_map(|open| open.boundary);
                if outer.any(|other| other.bytes().eq(own.bytes())) {
                    return Err(invalid);
                }
                Some(Open {
                    boundary: Some(own),
                    digest: kind.is("multipart", "digest"),
                })
            }
            Some((_, Ok(kind))) => kind.is("message", "rfc822").then(Open::default),
            None => self.in_digest().then(Open::default),
        };
        match encoded {
            Some(offset) if open.is_some() => Err(MimeError::EncodedComposite { offset }),
            _ => Ok(open),
        }
    }

    /// Whether the entity being read is a part of a `multipart/digest`.
    fn in_digest(&self) -> bool {
        self.open[..self.depth]
            .last()
            .is_some_and(|open| open.digest)
    }

    /// Opens an entity with parts, or takes the body of one without.
    fn content(&mut self, header: Header<'a>) -> Result<Option<Event<'a>>, MimeError> {
        let Some(open) = self.container(header)? else {
            let stop = self.next_delimiter(true);
            let body = self.region(stop);
            self.state = State::End(stop);
            return Ok(Some(Event::Body(body)));
        };
        let Some(slot) = self.open.get_mut(self.depth) else {
            return Err(MimeError::TooDeep { offset: self.at });
        };
        *slot = open;
        self.depth += 1;
        self.state = if open.boundary.is_some() {
            State::Preamble
        } else {
            State::Start(EntityKind::Message)
        };
        Ok(None)
    }

    /// Closes the last open entity, or takes the delimiter that belongs to it.
    fn unwind(&mut self, stop: Stop) -> Option<Event<'a>> {
        if let Some(delimiter) = stop
            && self.depth == delimiter.level + 1
        {
            self.state = if delimiter.close {
                self.depth -= 1;
                State::Epilogue
            } else {
                State::Start(EntityKind::Part)
            };
            return Some(Event::Delimiter {
                raw: self.take(delimiter.end),
                close: delimiter.close,
            });
        }
        let Some(last) = self.depth.checked_sub(1) else {
            self.state = State::Done;
            return None;
        };
        self.depth = last;
        // An enclosed message ends with its content; a multipart needs its
        // closing delimiter, which would have taken it off already.
        Some(Event::End {
            complete: self.open[last].boundary.is_none(),
        })
    }

    /// Makes one step. A step without an event leaves another one to make.
    fn step(&mut self) -> Result<Option<Event<'a>>, MimeError> {
        Ok(match self.state {
            State::Start(kind) => {
                self.state = State::Header(Header::default());
                Some(Event::Start(kind))
            }
            State::Header(header) => self.header(header)?,
            State::Content(header) => self.content(header)?,
            State::Preamble => {
                let stop = self.next_delimiter(true);
                self.state = State::Unwind(stop);
                let raw = self.region(stop);
                (!raw.is_empty()).then_some(Event::Preamble(raw))
            }
            State::Epilogue => {
                let stop = self.next_delimiter(false);
                self.state = State::End(stop);
                let raw = self.region(stop);
                (!raw.is_empty()).then_some(Event::Epilogue(raw))
            }
            State::End(stop) => {
                self.state = State::Unwind(stop);
                Some(Event::End { complete: true })
            }
            State::Unwind(stop) => self.unwind(stop),
            State::Done => None,
        })
    }
}

/// The length of `boundary` when `line` starts with it.
fn prefix_len(line: &[u8], boundary: Value<'_>) -> Option<usize> {
    let mut len = 0;
    for byte in boundary.bytes() {
        if line.get(len) != Some(&byte) {
            return None;
        }
        len += 1;
    }
    Some(len)
}

impl<'a> Iterator for Reader<'a, '_> {
    type Item = Result<Event<'a>, MimeError>;

    fn next(&mut self) -> Option<Self::Item> {
        while !matches!(self.state, State::Done) {
            match self.step() {
                Ok(Some(event)) => return Some(Ok(event)),
                Ok(None) => {}
                Err(refusal) => {
                    self.state = State::Done;
                    return Some(Err(refusal));
                }
            }
        }
        None
    }
}

impl core::iter::FusedIterator for Reader<'_, '_> {}
