// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use alloc::vec::Vec;

use crate::{
    Error, Event, Kind, Options, Profile, Width,
    form::{Form, append_item},
    head::{Head, encode as encode_event, preferred, size},
    track::{Frame, Keys, Place, Shape, Source, Track, is_whole},
};

/// Appends one data item to a caller's buffer.
///
/// A refusal restores the buffer to its length at [`Self::new`], and each later
/// call returns the same refusal. In the deterministic profile the appended
/// bytes are unspecified until [`Self::finish`] succeeds. A writer that is
/// dropped without it can leave partial bytes.
#[derive(Debug)]
pub struct Writer<'out> {
    out: &'out mut Vec<u8>,
    /// Length of the buffer before the item.
    base: usize,
    options: Options,
    track: Track,
    /// Present in the deterministic profile.
    form: Option<Form>,
    /// Bytes of the events in the order and widths given.
    given: u64,
    /// Bytes of the encoding with every open item closed as it stands.
    measured: u64,
    failed: Option<Error>,
}

impl<'out> Writer<'out> {
    /// Append one item after the bytes that `out` holds. The input limit is not
    /// used.
    pub fn new(out: &'out mut Vec<u8>, options: Options) -> Self {
        let source = if options.profile == Profile::Deterministic {
            Source::Deterministic
        } else {
            Source::Any
        };
        let keys = (options.profile != Profile::Structural)
            .then(|| Keys::new(options.limits.work, source));
        Self {
            base: out.len(),
            out,
            options,
            track: Track {
                keys,
                ..Track::default()
            },
            form: (options.profile == Profile::Deterministic).then(Form::default),
            given: 0,
            measured: 0,
            failed: None,
        }
    }

    /// Write an event with the shortest head and float width.
    ///
    /// # Errors
    /// Return a refusal of the event order, of a limit or of a repeated key.
    pub fn event(&mut self, event: &Event<'_>) -> Result<(), Error> {
        self.event_as(event, Width::Preferred)
    }

    /// Write an event with a stated argument size, to reproduce an encoding
    /// that is already fixed. [`Located::width`](crate::Located::width) gives
    /// the size that an input used. The deterministic profile admits
    /// [`Width::Preferred`] alone.
    ///
    /// # Errors
    /// Return [`Kind::Width`] for a size that the event does not admit, and
    /// what [`Self::event`] returns.
    pub fn event_as(&mut self, event: &Event<'_>, width: Width) -> Result<(), Error> {
        if let Some(error) = self.failed {
            return Err(error);
        }
        let written = match self.whole(event, width) {
            Some(written) => written,
            None => self.step(event, width),
        };
        written.map_err(|error| self.fail(error))
    }

    /// Write an integer: as itself where its argument fits 64 bits, and
    /// otherwise under tag 2 or 3 without leading zeros.
    ///
    /// # Errors
    /// Return what [`Self::event`] returns for the events written.
    pub fn integer(&mut self, value: i128) -> Result<(), Error> {
        let negative = value < 0;
        let magnitude = if negative { !value } else { value };
        self.bignum(negative, &magnitude.to_be_bytes())
    }

    /// Write the integer `n`, or `-1 - n` when `negative` is true, where `n` is
    /// `magnitude` as an unsigned big-endian number. The form is that of
    /// [`Self::integer`].
    ///
    /// # Errors
    /// Return what [`Self::event`] returns for the events written.
    pub fn bignum(&mut self, negative: bool, magnitude: &[u8]) -> Result<(), Error> {
        let zeros = magnitude.iter().take_while(|byte| **byte == 0).count();
        let digits = &magnitude[zeros..];
        if digits.len() > 8 {
            self.event(&Event::Tag(if negative { 3 } else { 2 }))?;
            return self.event(&Event::Bytes(digits));
        }
        let argument = digits.iter().fold(0, |n, byte| n << 8 | u64::from(*byte));
        self.event(&if negative {
            Event::Negative(argument)
        } else {
            Event::Unsigned(argument)
        })
    }

    /// Confirm that the item is complete.
    ///
    /// # Errors
    /// Return the earlier refusal, or [`Kind::Order`] for an item that is empty
    /// or unfinished.
    pub fn finish(mut self) -> Result<(), Error> {
        if let Some(error) = self.failed {
            return Err(error);
        }
        if self.track.done {
            return Ok(());
        }
        let error = self.error(Kind::Order);
        Err(self.fail(error))
    }

    fn fail(&mut self, error: Error) -> Error {
        self.out.truncate(self.base);
        self.failed = Some(error);
        error
    }

    /// A refusal of the event that comes next.
    fn error(&self, kind: Kind) -> Error {
        Error {
            kind,
            offset: self.offset(),
        }
    }

    /// The place of the next event in the encoding of the events as given.
    fn offset(&self) -> usize {
        usize::try_from(self.given).unwrap_or(usize::MAX)
    }

    /// Write an event in its preferred width that is a whole item of an array,
    /// a whole value or a whole key. Give none, with nothing changed, for any
    /// other event and for each refusal other than that of a key:
    /// [`Self::step`] decides those.
    #[inline]
    fn whole(&mut self, event: &Event<'_>, width: Width) -> Option<Result<(), Error>> {
        if !is_whole(event) || width != Width::Preferred {
            return None;
        }
        let (head, content) = preferred(event)?;
        self.item(head, content, !event.is_signed())
    }

    /// Write a whole item for [`Self::whole`]. `stands` tells that its bytes
    /// are a key as [`Track::pass`] needs it.
    fn item(&mut self, head: Head, content: &[u8], stands: bool) -> Option<Result<(), Error>> {
        let in_key = self.track.in_key();
        let top = self.track.direct()?;
        if top.is_full() || !stands && (in_key || !top.counts_next()) {
            return None;
        }
        let more = if self.form.is_some() { growth(top) } else { 0 };
        let given = head.len() as u64 + content.len() as u64;
        let measured = self.measured.saturating_add(given + more);
        if measured > self.options.limits.output as u64 {
            return None;
        }
        let start = self.out.len();
        append_item(self.out, head, content).ok()?;
        self.measured = measured;
        let place = Place {
            start,
            end: self.out.len(),
            offset: self.offset(),
        };
        let key = match self.track.pass(self.out, place, || stands) {
            Ok(key) => key,
            Err(refusal) => return refusal.map(Err),
        };
        if key
            && let Some(form) = &mut self.form
            && form.whole_key(start, place.end).is_err()
        {
            return Some(Err(self.error(Kind::Allocation)));
        }
        self.given = self.given.saturating_add(given);
        Some(Ok(()))
    }

    fn step(&mut self, event: &Event<'_>, width: Width) -> Result<(), Error> {
        let (top, chunk) = (self.track.top(), self.track.string.is_some());
        self.admit(event, top).map_err(|kind| self.error(kind))?;
        if self.form.is_some() && width != Width::Preferred {
            return Err(self.error(Kind::Width));
        }
        let Some((head, content)) = encode_event(event, width) else {
            return Err(self.error(Kind::Width));
        };
        let limits = self.options.limits;
        let nests = matches!(
            event,
            Event::BeginArray(_) | Event::BeginMap(_) | Event::Tag(_)
        );
        if nests && self.track.frames.len() >= limits.depth {
            return Err(self.error(Kind::Depth));
        }
        // The end of a definite array or map has no byte.
        let end = matches!(event, Event::End);
        let silent = end && !chunk && top.is_some_and(|top| top.definite);
        let given = if silent {
            0
        } else {
            head.len() as u64 + content.len() as u64
        };
        self.measured = self.measured.saturating_add(match &self.form {
            Some(form) if chunk || end => form.cost(event, given),
            Some(form) => form.cost(event, given) + top.as_ref().map_or(0, growth),
            None => given,
        });
        if self.measured > limits.output as u64 {
            return Err(Error {
                kind: Kind::Output,
                offset: limits.output,
            });
        }
        let start = self.out.len();
        let at_key = !end && self.track.at_key();
        let written = if let Some(form) = &mut self.form {
            if at_key {
                form.begin_key(start);
            }
            let ascending = self.track.ascending();
            form.push(
                self.out,
                event,
                top,
                chunk,
                Some((head, content)),
                ascending,
            )
        } else if silent {
            Ok(())
        } else {
            append_item(self.out, head, content)
        };
        if written.is_err() {
            return Err(self.error(Kind::Allocation));
        }
        let place = Place {
            start,
            end: self.out.len(),
            offset: self.offset(),
        };
        let key = self.track.event(self.out, event, place)?;
        if key
            && let Some(form) = &mut self.form
            && form.end_key(place.end).is_err()
        {
            return Err(self.error(Kind::Allocation));
        }
        self.given = self.given.saturating_add(given);
        Ok(())
    }

    /// Check that the event can stand here, in the order of the contract.
    fn admit(&self, event: &Event<'_>, top: Option<Frame>) -> Result<(), Kind> {
        if self.track.done {
            return Err(Kind::Order);
        }
        if let Some(string) = self.track.string {
            return match (string, event) {
                (2, Event::Bytes(_)) | (3, Event::Text(_)) | (_, Event::End) => Ok(()),
                _ => Err(Kind::Chunk),
            };
        }
        if matches!(event, Event::End) {
            let closes = top.is_some_and(|top| top.is_full() || top.is_open_ended());
            return if closes { Ok(()) } else { Err(Kind::Order) };
        }
        if top.is_some_and(|top| top.is_full()) {
            return Err(Kind::Order);
        }
        if matches!(event, Event::Simple(20..=31)) {
            return Err(Kind::Simple);
        }
        let number = top.is_some_and(|top| top.shape == Shape::Big);
        if number
            && self.options.profile != Profile::Structural
            && !matches!(event, Event::Bytes(_) | Event::BeginBytes)
        {
            return Err(Kind::TagContent);
        }
        Ok(())
    }
}

/// Bytes by which one more item lengthens the head of an indefinite array or
/// map that becomes definite.
#[inline]
fn growth(top: &Frame) -> u64 {
    if !top.definite && !top.is_tag() && top.counts_next() {
        size(top.count + 1) - size(top.count)
    } else {
        0
    }
}

/// Encode the events of one item.
///
/// # Errors
/// Return the first refusal of [`Writer`].
pub fn encode(events: &[Event<'_>], options: Options) -> Result<Vec<u8>, Error> {
    let mut out = Vec::new();
    encode_into(events, options, &mut out)?;
    Ok(out)
}

/// Append the encoding of the events of one item. A refusal restores `out`.
///
/// # Errors
/// Return the first refusal of [`Writer`].
pub fn encode_into(events: &[Event<'_>], options: Options, out: &mut Vec<u8>) -> Result<(), Error> {
    let mut writer = Writer::new(out, options);
    for event in events {
        writer.event(event)?;
    }
    writer.finish()
}
