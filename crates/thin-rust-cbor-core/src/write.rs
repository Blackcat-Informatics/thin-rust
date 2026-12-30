// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use crate::{NaNKeyPolicy, Storage, storage::Buffer};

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
pub struct Writer<'out, S: Storage> {
    out: S::Output<'out>,
    replay: Option<&'out mut S::Frames<Frame, 4>>,
    /// Length of the buffer before the item.
    base: usize,
    options: Options,
    track: Track<S>,
    /// Present in the deterministic profile.
    form: Option<Form<S>>,
    /// Bytes of the events in the order and widths given.
    given: u64,
    /// Bytes of the encoding with every open item closed as it stands.
    measured: u64,
    failed: Option<Error>,
}

impl<'out, S: Storage> Writer<'out, S> {
    /// Append one item after the bytes that `out` holds. The input limit is not
    /// used.
    pub fn new(out: &'out mut S::Destination, mut options: Options) -> Self {
        let out = S::output(out);
        options.limits.output = options.limits.output.min(out.limit() - out.len());
        let source = if options.profile == Profile::Deterministic {
            Source::Deterministic
        } else {
            Source::Any
        };
        let keys = (options.profile != Profile::Structural)
            .then(|| Keys::new(options.limits.work, source));
        Self {
            replay: None,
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

    /// Set key equality before writing. A call after the first event has no effect.
    #[must_use]
    pub fn with_nan_policy(mut self, policy: NaNKeyPolicy) -> Self {
        if self.given == 0
            && let Some(keys) = &mut self.track.keys
        {
            keys.policy = policy;
        }
        self
    }
    /// Number of bytes appended so far.
    #[must_use]
    pub fn written(&self) -> usize {
        self.out.len() - self.base
    }
    /// Confirm an item and return its encoded length.
    ///
    /// # Errors
    /// Return the same errors as [`Self::finish`].
    pub fn finish_len(self) -> Result<usize, Error> {
        let length = self.written();
        self.finish().map(|()| length)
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
        self.confirm()
    }

    pub(crate) fn confirm(&mut self) -> Result<(), Error> {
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
        self.whole_item(head, content, !event.is_signed(self.track.policy()))
    }

    /// Write a whole item for [`Self::whole`]. `stands` tells that its bytes
    /// are a key as [`Track::pass`] needs it.
    fn whole_item(
        &mut self,
        head: Head,
        content: &[u8],
        stands: bool,
    ) -> Option<Result<(), Error>> {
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
        append_item(&mut self.out, head, content).ok()?;
        self.measured = measured;
        let place = Place {
            start,
            end: self.out.len(),
            offset: self.offset(),
        };
        let key = match self.track.pass(&self.out, place, || stands) {
            Ok(key) => key,
            Err(refusal) => return refusal.map(Err),
        };
        if key
            && let Some(form) = &mut self.form
            && let Err(kind) = form.whole_key(start, place.end)
        {
            return Some(Err(self.error(kind)));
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
                &mut self.out,
                event,
                top,
                chunk,
                Some((head, content)),
                ascending,
            )
        } else if silent {
            Ok(())
        } else {
            append_item(&mut self.out, head, content)
        };
        if let Err(kind) = written {
            return Err(self.error(kind));
        }
        let place = Place {
            start,
            end: self.out.len(),
            offset: self.offset(),
        };
        let key = self.track.event(&self.out, event, place)?;
        if key
            && let Some(form) = &mut self.form
            && let Err(kind) = form.end_key(place.end)
        {
            return Err(self.error(kind));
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

impl<S: Storage> Writer<'_, S> {
    /// Write consecutive unsigned integers with preferred heads. A scalar
    /// outside an array follows ordinary event ordering rules.
    ///
    /// # Errors
    /// Refuse and roll back at the same event as repeated [`Self::event`].
    pub fn write_unsigned(&mut self, values: &[u64]) -> Result<(), Error> {
        if let Some(error) = self.failed {
            return Err(error);
        }
        for chunk in values.chunks(32) {
            if let Some(block) = chunk.first_chunk::<32>()
                && self.write_block(block)
            {
                continue;
            }
            for &value in chunk {
                self.event(&Event::Unsigned(value))?;
            }
        }
        Ok(())
    }

    fn write_block(&mut self, values: &[u64; 32]) -> bool {
        if self.track.in_key() {
            return false;
        }
        let Some(top) = self.track.direct() else {
            return false;
        };
        if top.shape != Shape::Array || top.remaining() < 32 {
            return false;
        }
        let width = size(values[0]);
        if !values.iter().all(|&n| size(n) == width) {
            return false;
        }
        let cost = width * 32;
        let extra = if self.form.is_some() && !top.definite {
            size(top.count + 32) - size(top.count)
        } else {
            0
        };
        if self.measured.saturating_add(cost + extra) > self.options.limits.output as u64 {
            return false;
        }
        let bytes = usize::try_from(cost).unwrap_or(usize::MAX);
        if self.out.try_reserve(bytes).is_err() {
            return false;
        }
        let start = self.out.len();
        self.out.resize(start + bytes, 0);
        let output = &mut self.out[start..];
        match width {
            1 => {
                for (slot, n) in output.iter_mut().zip(values) {
                    *slot = n.to_be_bytes()[7];
                }
            }
            2 => pack::<2>(output, values, 24),
            3 => pack::<3>(output, values, 25),
            5 => pack::<5>(output, values, 26),
            _ => pack::<9>(output, values, 27),
        }
        top.count += 32;
        self.given = self.given.saturating_add(cost);
        self.measured += cost + extra;
        true
    }
}

fn pack<const W: usize>(out: &mut [u8], values: &[u64; 32], head: u8) {
    for (dst, n) in out.as_chunks_mut::<W>().0.iter_mut().zip(values) {
        dst[0] = head;
        dst[1..].copy_from_slice(&n.to_be_bytes()[9 - W..]);
    }
}

/// Reusable scratch for writing independent items.
#[derive(Debug, Default)]
pub struct Encoder<S: Storage> {
    replay: S::Frames<Frame, 4>,
    track: Track<S>,
    form: Form<S>,
}
impl<S: Storage> Encoder<S> {
    /// Reserve scratch. Reserve destination bytes separately before writing.
    ///
    /// # Errors
    /// Return a storage refusal at offset zero.
    pub fn prepare(&mut self, w: crate::Workspace) -> Result<(), Error> {
        self.replay
            .try_reserve(w.depth)
            .map_err(crate::preparation)?;
        self.track.prepare(w).map_err(crate::preparation)?;
        self.form.prepare(w).map_err(crate::preparation)
    }
    /// Discard logical state while retaining capacity.
    pub fn reset(&mut self) {
        self.track.reset();
        self.form.reset();
    }
    /// Heap bytes retained outside the encoder object and destination.
    #[must_use]
    pub fn workspace_bytes(&self) -> usize {
        self.track.bytes() + self.form.bytes() + self.replay.heap_bytes()
    }
    /// Return all heap storage.
    pub fn release(&mut self) {
        *self = Self::default();
    }

    /// Write an item, returning the appended byte count.
    ///
    /// # Errors
    /// Restore the destination length and return the first writer refusal.
    pub fn encode_into(
        &mut self,
        events: &[Event<'_>],
        options: Options,
        out: &mut S::Destination,
    ) -> Result<usize, Error> {
        self.write(options, out, |writer| {
            events.iter().try_for_each(|event| writer.event(event))
        })
    }
    /// Feed a writer using retained scratch. Confirm exactly one item.
    ///
    /// # Errors
    /// Roll back on the first callback or writer refusal.
    pub fn write(
        &mut self,
        options: Options,
        out: &mut S::Destination,
        feed: impl FnOnce(&mut Writer<'_, S>) -> Result<(), Error>,
    ) -> Result<usize, Error> {
        let mut writer = Writer::<S>::new(out, options);
        writer.replay = Some(&mut self.replay);
        writer.track.exchange(&mut self.track);
        if let Some(form) = &mut writer.form {
            core::mem::swap(form, &mut self.form);
        }
        let result = feed(&mut writer)
            .and_then(|()| writer.confirm())
            .map(|()| writer.written());
        if result.is_err() {
            writer.out.truncate(writer.base);
        }
        if let Some(form) = writer.form {
            self.form = form;
        }
        if writer.track.keys.is_none() {
            writer.track.keys = self.track.keys.take();
        }
        self.track = writer.track;
        self.track.reset();
        self.form.reset();
        result
    }
}

impl<S: Storage> Writer<'_, S> {
    /// Replay a validated item through the destination profile and its budgets.
    ///
    /// # Errors
    /// Roll back on a reader or writer refusal.
    pub fn item(&mut self, item: crate::Item<'_>) -> Result<(), Error> {
        if let Some(error) = self.failed {
            return Err(error);
        }
        let mut reader = crate::Reader::<S>::replay(item);
        if let Some(frames) = &mut self.replay {
            reader.exchange_frames(frames);
        }
        let result = (|| {
            while let Some(event) = reader.next_located()? {
                self.event_as(
                    &event.event,
                    if self.form.is_some() {
                        Width::Preferred
                    } else {
                        event.width
                    },
                )?;
            }
            reader.drain().map(|_| ())
        })();
        if let Some(frames) = &mut self.replay {
            reader.exchange_frames(frames);
            frames.clear();
        }
        result.map_err(|error| self.fail(error))
    }
}

/// Failure while forwarding a record.
#[derive(Debug, PartialEq, Eq)]
pub enum SendError<E> {
    /// Invalid CBOR or a resource refusal.
    Wire(Error),
    /// First failed sink call. Earlier calls may have published a prefix.
    Sink(E),
}

impl<'out, S: Storage> Writer<'out, S> {
    /// Emit one deterministic item to a fallible sink without staging values.
    /// Supply definite lengths, already ordered keys and preferred bignums.
    /// Scratch holds keys of open maps. Discard its contents on return.
    /// Writes are provisional until success.
    ///
    /// # Errors
    /// Stop at the first sink error, wire refusal or storage limit. Earlier
    /// calls to the sink can have published a prefix.
    pub fn direct<'a, E>(
        scratch: &'out mut S::Destination,
        limits: crate::Limits,
        events: impl IntoIterator<Item = Event<'a>>,
        mut send: impl FnMut(&[u8]) -> Result<(), E>,
    ) -> Result<(), SendError<E>> {
        let mut writer = Self::new(
            scratch,
            Options {
                profile: Profile::Deterministic,
                limits,
            },
        );
        writer.track.keys = Some(Keys::new(limits.work, Source::Ordered));
        for event in events {
            let (head, content) = writer
                .direct_event(&event, limits)
                .map_err(SendError::Wire)?;
            if let Some(head) = head {
                let (first, last) = head.bytes();
                send(&first[..head.len().min(8)]).map_err(SendError::Sink)?;
                if head.len() == 9 {
                    send(&[last]).map_err(SendError::Sink)?;
                }
                if !content.is_empty() {
                    send(content).map_err(SendError::Sink)?;
                }
            }
        }
        writer.finish().map_err(SendError::Wire)
    }

    fn direct_event<'a>(
        &mut self,
        event: &Event<'a>,
        limits: crate::Limits,
    ) -> Result<(Option<Head>, &'a [u8]), Error> {
        let top = self.track.top();
        self.admit(event, top).map_err(|kind| self.error(kind))?;
        if matches!(
            event,
            Event::BeginArray(None) | Event::BeginMap(None) | Event::BeginText | Event::BeginBytes
        ) {
            return Err(self.error(Kind::Indefinite));
        }
        if matches!(
            event,
            Event::BeginArray(_) | Event::BeginMap(_) | Event::Tag(_)
        ) && self.track.frames.len() >= limits.depth
        {
            return Err(self.error(Kind::Depth));
        }
        if top.is_some_and(|f| f.shape == Shape::Big)
            && matches!(event,Event::Bytes(b) if b.len()<=8||b[0]==0)
        {
            return Err(self.error(Kind::Bignum));
        }
        let (head, content) = preferred(event).ok_or_else(|| self.error(Kind::Width))?;
        let end = matches!(event, Event::End);
        let next = self.given.saturating_add(if end {
            0
        } else {
            head.len() as u64 + content.len() as u64
        });
        if next > limits.output as u64 {
            return Err(Error {
                kind: Kind::Output,
                offset: limits.output,
            });
        }
        let start = self.out.len();
        if !end && (self.track.at_key() || self.track.retaining()) {
            append_item(&mut self.out, head, content).map_err(|kind| {
                self.error(if kind == Kind::Output {
                    Kind::Workspace
                } else {
                    kind
                })
            })?;
        }
        let place = Place {
            start,
            end: self.out.len(),
            offset: self.offset(),
        };
        self.track.event(&self.out, event, place)?;
        if end
            && !self.track.retaining()
            && let Some(frame) = top
            && frame.shape == Shape::Map
        {
            // A map that just completed a key still belongs to its parent.
            if !self
                .track
                .top()
                .is_some_and(|parent| parent.shape == Shape::Map && parent.value)
            {
                self.out.truncate(frame.start);
            }
        }
        self.given = next;
        Ok(((!end).then_some(head), content))
    }
}
