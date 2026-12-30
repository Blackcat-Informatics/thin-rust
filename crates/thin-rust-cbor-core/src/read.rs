// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use crate::{NaNKeyPolicy, Storage};
use core::str;

use crate::{
    Error, Event, Float, Kind, Located, Options, Profile, Width,
    head::size,
    track::{Frame, Keys, Place, Shape, Source, Track, stands_for_itself},
};

/// Reads one data item as events that borrow from the input.
///
/// After a refusal each call returns the same refusal. After `Ok(None)` each
/// call returns `Ok(None)`.
#[derive(Debug)]
pub struct Reader<'a, S: Storage> {
    input: &'a [u8],
    at: usize,
    /// The item reads no byte from here on.
    end: usize,
    /// The input is one item, and nothing may follow it.
    whole: bool,
    options: Options,
    track: Track<S>,
    /// The first validity failure that the structural profile passed.
    verdict: Option<Error>,
    failed: Option<Error>,
    finished: bool,
    /// Earliest byte to probe again after a mixed group.
    next_probe: usize,
}

/// The initial byte and argument of one item.
#[derive(Clone, Copy)]
struct Parsed {
    major: u8,
    info: u8,
    argument: u64,
    width: Width,
    /// First byte after the head.
    body: usize,
}

const fn refuse<T>(kind: Kind, offset: usize) -> Result<T, Error> {
    Err(Error { kind, offset })
}

impl<'a, S: Storage> Reader<'a, S> {
    /// Read an input that is exactly one item.
    ///
    /// # Errors
    /// Return [`Kind::Input`] for more bytes than the input limit.
    pub fn new(input: &'a [u8], options: Options) -> Result<Self, Error> {
        if input.len() > options.limits.input {
            return refuse(Kind::Input, options.limits.input);
        }
        Ok(Self::with(input, 0, input.len(), true, options))
    }

    /// Read the one item of a sequence that begins at byte `start`.
    ///
    /// Bytes after the item are not examined. Offsets count from the start of
    /// `input`, and the limits apply to this item alone. Nothing is read here:
    /// the first read call reports a missing or oversized item.
    #[must_use]
    pub fn item(input: &'a [u8], start: usize, options: Options) -> Self {
        let end = start.saturating_add(options.limits.input).min(input.len());
        Self::with(input, start, end, false, options)
    }

    fn with(input: &'a [u8], at: usize, end: usize, whole: bool, options: Options) -> Self {
        let source = if options.profile == Profile::Deterministic {
            Source::Ordered
        } else {
            Source::Any
        };
        Self {
            input,
            at,
            end,
            whole,
            options,
            track: Track {
                keys: Some(Keys::new(options.limits.work, source)),
                ..Track::default()
            },
            verdict: None,
            failed: None,
            finished: false,
            next_probe: 0,
        }
    }

    pub(crate) fn exchange_frames(&mut self, frames: &mut S::Frames<Frame, 4>) {
        core::mem::swap(&mut self.track.frames, frames);
    }

    // An Item carries a successful verdict. The enclosing writer owns
    // the depth, key budgets, profile and offsets for this replay.
    pub(crate) fn replay(item: Item<'a>) -> Self {
        let mut options = Options::default();
        options.limits.depth = usize::MAX;
        let mut reader = Self::with(item.0, 0, item.0.len(), true, options);
        reader.track.keys = None;
        reader
    }

    /// Set key equality before reading. A call after the first event has no effect.
    #[must_use]
    pub fn with_nan_policy(mut self, policy: NaNKeyPolicy) -> Self {
        if self.track.frames.is_empty()
            && self.track.string.is_none()
            && let Some(keys) = &mut self.track.keys
        {
            keys.policy = policy;
        }
        self
    }

    /// Read the next event, or none after a complete item.
    ///
    /// # Errors
    /// Return the first refusal in input order.
    pub fn next_event(&mut self) -> Result<Option<Event<'a>>, Error> {
        self.next(|event, _start, _end, _width| event)
    }

    /// Read the next event with its byte range and the width of its head.
    ///
    /// # Errors
    /// Return the first refusal in input order.
    pub fn next_located(&mut self) -> Result<Option<Located<'a>>, Error> {
        self.next(|event, start, end, width| Located {
            event,
            start,
            end,
            width,
        })
    }

    /// Read the next event and give it in the form that `make` builds.
    #[inline]
    fn next<T>(
        &mut self,
        make: impl Fn(Event<'a>, usize, usize, Width) -> T,
    ) -> Result<Option<T>, Error> {
        if let Some(error) = self.failed {
            return Err(error);
        }
        let error = match self.whole(&make) {
            Ok(event) => return Ok(Some(event)),
            Err(Some(error)) => error,
            Err(None) => match self.step() {
                Ok(located) => {
                    return Ok(located.map(|at| make(at.event, at.start, at.end, at.width)));
                }
                Err(error) => error,
            },
        };
        self.failed = Some(error);
        Err(error)
    }

    /// Read a number, a simple value or a definite string that stands directly
    /// in an array or a map. The error is none, with nothing changed, for
    /// anything else and for each refusal other than that of a key:
    /// [`Self::step`] decides those.
    ///
    /// Each event is built once, where the caller receives it. A copy of an
    /// event just written would stall the processor.
    #[inline]
    fn whole<T>(
        &mut self,
        make: &impl Fn(Event<'a>, usize, usize, Width) -> T,
    ) -> Result<T, Option<Error>> {
        let top = self.track.direct().ok_or(None)?;
        if top.is_full() {
            return Err(None);
        }
        let start = self.at;
        let input = &self.input[..self.end];
        let byte = *input.get(start).ok_or(None)?;
        let (major, info) = (byte >> 5, byte & 31);
        let (width, argument, body) = argument(input, start + 1, info).ok_or(None)?;
        let shortest = size(argument) == (body - start) as u64;
        let deterministic = self.options.profile == Profile::Deterministic;
        if deterministic && !shortest && major != 7 {
            return Err(None);
        }
        match major {
            0 => {
                self.pass(start, body, || shortest)?;
                Ok(make(Event::Unsigned(argument), start, body, width))
            }
            1 => {
                self.pass(start, body, || shortest)?;
                Ok(make(Event::Negative(argument), start, body, width))
            }
            2 | 3 => {
                let len = usize::try_from(argument).map_err(|_wide| None)?;
                let content = input[body..].get(..len).ok_or(None)?;
                let end = body + len;
                if major == 2 {
                    self.pass(start, end, || shortest)?;
                    return Ok(make(Event::Bytes(content), start, end, width));
                }
                let text = str::from_utf8(content).map_err(|_invalid| None)?;
                self.pass(start, end, || shortest)?;
                Ok(make(Event::Text(text), start, end, width))
            }
            7 => {
                let head = Parsed {
                    major,
                    info,
                    argument,
                    width,
                    body,
                };
                if (width == Width::One && argument < 32)
                    || (deterministic && check_shortest(head, start).is_err())
                {
                    return Err(None);
                }
                let event = simple_or_float(head);
                let policy = self.track.policy();
                self.pass(start, body, || {
                    stands_for_itself(&event, body - start, policy)
                })?;
                Ok(make(event, start, body, width))
            }
            _ => Err(None),
        }
    }

    /// Take a valid item that is one event. `stands` is that of
    /// [`Track::pass`], and so is an error of none.
    #[inline]
    fn pass(
        &mut self,
        start: usize,
        end: usize,
        stands: impl Fn() -> bool,
    ) -> Result<(), Option<Error>> {
        let place = Place {
            start,
            end,
            offset: start,
        };
        match self.track.pass(self.input, place, stands) {
            Err(Some(error)) if error.kind == Kind::Duplicate => self.invalid(error)?,
            taken => {
                taken?;
            }
        }
        self.at = end;
        Ok(())
    }

    /// The offset after the last byte of the last event. After `Ok(None)` from
    /// a reader of a sequence item, this is the start of the next item.
    #[must_use]
    pub fn position(&self) -> usize {
        self.at
    }

    /// Read the rest and confirm the item.
    ///
    /// # Errors
    /// Return the first refusal. In the structural profile, return the verdict
    /// on an item that is complete and not valid.
    pub fn finish(self) -> Result<(), Error> {
        self.finish_item().map(|_next| ())
    }

    /// Read the rest of a sequence item. Give the offset of the next item.
    ///
    /// # Errors
    /// Return what [`Self::finish`] returns.
    pub fn finish_item(mut self) -> Result<usize, Error> {
        self.drain()
    }

    pub(crate) fn drain(&mut self) -> Result<usize, Error> {
        loop {
            self.skip_runs();
            if self.next(|_, _, _, _| ())?.is_none() {
                break;
            }
        }
        self.verdict.map_or(Ok(self.at), Err)
    }

    /// The verdict on the validity of the item, once a call has returned
    /// `Ok(None)`. It is a [`Kind::Duplicate`] or [`Kind::TagContent`] error
    /// for an item that only the structural profile passes.
    #[must_use]
    pub fn validity(&self) -> Option<Result<(), Error>> {
        self.finished.then(|| self.verdict.map_or(Ok(()), Err))
    }

    #[inline]
    fn step(&mut self) -> Result<Option<Located<'a>>, Error> {
        if self.track.done {
            if self.whole && self.at < self.input.len() {
                return refuse(Kind::Trailing, self.at);
            }
            self.finished = true;
            return Ok(None);
        }
        let top = self.track.top();
        let located = if top.is_some_and(|top| top.is_full()) && self.track.string.is_none() {
            Located {
                event: Event::End,
                start: self.at,
                end: self.at,
                width: Width::Preferred,
            }
        } else {
            self.read(top)?
        };
        let place = Place {
            start: located.start,
            end: located.end,
            offset: located.start,
        };
        if let Err(error) = self.track.event(self.input, &located.event, place) {
            if error.kind != Kind::Duplicate {
                return Err(error);
            }
            self.invalid(error)?;
        }
        self.at = located.end;
        Ok(Some(located))
    }

    /// Refuse an item that is not valid, or note it in the structural profile.
    fn invalid(&mut self, error: Error) -> Result<(), Error> {
        if self.options.profile != Profile::Structural {
            return Err(error);
        }
        self.verdict = self.verdict.or(Some(error));
        if let Some(keys) = &mut self.track.keys {
            keys.disable();
        }
        Ok(())
    }

    /// The refusal of an item that needs a byte at the end.
    fn missing(&self) -> Error {
        if self.end == self.input.len() {
            Error {
                kind: Kind::Truncated,
                offset: self.end,
            }
        } else {
            Error {
                kind: Kind::Input,
                offset: self.end,
            }
        }
    }

    /// Read the event that begins at the current byte.
    fn read(&mut self, top: Option<Frame>) -> Result<Located<'a>, Error> {
        let start = self.at;
        let Some(head) = self.head(top)? else {
            return Ok(Located {
                event: Event::End,
                start,
                end: start + 1,
                width: Width::Preferred,
            });
        };
        if head.major == 7 && head.width == Width::One && head.argument < 32 {
            return refuse(Kind::Simple, start);
        }
        let big = self.track.string.is_none() && top.is_some_and(|top| top.shape == Shape::Big);
        if big && head.major != 2 {
            self.invalid(Error {
                kind: Kind::TagContent,
                offset: start,
            })?;
        }
        let deterministic = self.options.profile == Profile::Deterministic;
        if deterministic {
            check_shortest(head, start)?;
        }
        if matches!(head.major, 4..=6) && self.track.frames.len() >= self.options.limits.depth {
            return refuse(Kind::Depth, start);
        }
        let mut end = head.body;
        let indefinite = head.info == 31;
        let event = match head.major {
            0 => Event::Unsigned(head.argument),
            1 => Event::Negative(head.argument),
            2 if indefinite => Event::BeginBytes,
            3 if indefinite => Event::BeginText,
            2 | 3 => {
                let content = usize::try_from(head.argument)
                    .ok()
                    .and_then(|len| self.input[..self.end].get(end..)?.get(..len))
                    .ok_or_else(|| self.missing())?;
                let from = end;
                end += content.len();
                if head.major == 3 {
                    match str::from_utf8(content) {
                        Ok(text) => Event::Text(text),
                        Err(error) => return refuse(Kind::Utf8, from + error.valid_up_to()),
                    }
                } else if deterministic && big && (content.len() <= 8 || content[0] == 0) {
                    return refuse(Kind::Bignum, start);
                } else {
                    Event::Bytes(content)
                }
            }
            4 => Event::BeginArray((!indefinite).then_some(head.argument)),
            5 => Event::BeginMap((!indefinite).then_some(head.argument)),
            6 => Event::Tag(head.argument),
            _ => simple_or_float(head),
        };
        Ok(Located {
            event,
            start,
            end,
            width: head.width,
        })
    }

    /// Read a head, or give none for a break that closes the innermost item.
    #[inline]
    fn head(&self, top: Option<Frame>) -> Result<Option<Parsed>, Error> {
        let start = self.at;
        let input = &self.input[..self.end];
        let Some(&byte) = input.get(start) else {
            return Err(self.missing());
        };
        let string = self.track.string;
        if byte == 0xff {
            if string.is_some() || top.is_some_and(|top| top.is_open_ended()) {
                return Ok(None);
            }
            return refuse(Kind::Break, start);
        }
        let (major, info) = (byte >> 5, byte & 31);
        if string.is_some_and(|string| string != major || info == 31) {
            return refuse(Kind::Chunk, start);
        }
        let body = start + 1;
        let following = match info {
            0..=27 => argument(input, body, info),
            31 if matches!(major, 2..=5) => Some((Width::Preferred, u64::from(info), body)),
            _ => return refuse(Kind::Additional, start),
        };
        let Some((width, argument, body)) = following else {
            return Err(self.missing());
        };
        Ok(Some(Parsed {
            major,
            info,
            argument,
            width,
            body,
        }))
    }
}

/// The width of a head, its argument and the first byte after it, or none where
/// the input ends in it or `info` states no argument. The initial byte ends at
/// `body`.
#[inline]
pub(crate) fn argument(input: &[u8], body: usize, info: u8) -> Option<(Width, u64, usize)> {
    let rest = &input[body..];
    Some(match info {
        0..=23 => (Width::Immediate, u64::from(info), body),
        24 => (Width::One, u64::from(*rest.first()?), body + 1),
        25 => {
            let bytes = *rest.first_chunk()?;
            (Width::Two, u64::from(u16::from_be_bytes(bytes)), body + 2)
        }
        26 => {
            let bytes = *rest.first_chunk()?;
            (Width::Four, u64::from(u32::from_be_bytes(bytes)), body + 4)
        }
        27 => {
            let bytes = *rest.first_chunk()?;
            (Width::Eight, u64::from_be_bytes(bytes), body + 8)
        }
        _ => return None,
    })
}

/// Refuse a head that the deterministic encoding does not have.
fn check_shortest(head: Parsed, start: usize) -> Result<(), Error> {
    if head.info == 31 {
        return refuse(Kind::Indefinite, start);
    }
    if head.major == 7 {
        let shorter = match head.width {
            Width::Four => Float::from_single(head.argument).half().is_some(),
            Width::Eight => Float::from_bits(head.argument).single().is_some(),
            _ => false,
        };
        if shorter {
            return refuse(Kind::FloatWidth, start);
        }
    } else if size(head.argument) < (head.body - start) as u64 {
        return refuse(Kind::NonShortest, start);
    }
    Ok(())
}

/// The event of major type 7. A value in one following byte is at least 32.
fn simple_or_float<'a>(head: Parsed) -> Event<'a> {
    match (head.width, head.argument) {
        (Width::Two, bits) => Event::Float(Float::from_half(bits)),
        (Width::Four, bits) => Event::Float(Float::from_single(bits)),
        (Width::Eight, bits) => Event::Float(Float::from_bits(bits)),
        (_, 20) => Event::Bool(false),
        (_, 21) => Event::Bool(true),
        (_, 22) => Event::Null,
        (_, 23) => Event::Undefined,
        (_, value) => Event::Simple(value.to_be_bytes()[7]),
    }
}

// Keep the lanes independent so a compiler can lower the group test to
// packed compares. A mixed group is left at the scalar cursor.
const LANES: usize = 32;
#[inline]
fn group<const W: usize>(input: &[u8], head: u8, shortest: bool) -> bool {
    let Some(items) = input.as_chunks::<W>().0.first_chunk::<LANES>() else {
        return false;
    };
    let mut bad = 0u8;
    for item in items {
        bad |= if W == 1 {
            u8::from(item[0] >= 24)
        } else {
            item[0] ^ head
        };
        if shortest && W > 1 {
            bad |= u8::from(match W {
                2 => item[1] < 24,
                3 => item[1] == 0,
                5 => item[1] | item[2] == 0,
                _ => item[1] | item[2] | item[3] | item[4] == 0,
            });
        }
    }
    bad == 0
}

impl<S: Storage> Reader<'_, S> {
    #[inline]
    fn run(&mut self, limit: usize) -> usize {
        if self.at < self.next_probe
            || self.failed.is_some()
            || self.track.in_key()
            || limit < LANES
        {
            return 0;
        }
        let Some(top) = self.track.direct() else {
            return 0;
        };
        if top.shape != Shape::Array || top.remaining() < LANES {
            return 0;
        }
        let Some(input) = self.input.get(self.at..self.end) else {
            return 0;
        };
        let shortest = self.options.profile == Profile::Deterministic;
        let width = match input.first() {
            Some(0..=23) if group::<1>(input, 0, false) => 1,
            Some(24) if group::<2>(input, 24, shortest) => 2,
            Some(25) if group::<3>(input, 25, shortest) => 3,
            Some(26) if group::<5>(input, 26, shortest) => 5,
            Some(27) if group::<9>(input, 27, shortest) => 9,
            _ => {
                // Overlapping checks of the same mixed group cost more than
                // scalar decoding. Leave the cursor and all budgets untouched.
                self.next_probe = self.at.saturating_add(LANES);
                return 0;
            }
        };
        top.count += LANES as u64;
        self.at += width * LANES;
        width
    }

    #[inline]
    fn skip_runs(&mut self) {
        if self
            .track
            .frames
            .last()
            .is_some_and(|top| top.shape == Shape::Array)
        {
            while self.run(usize::MAX) != 0 {}
        }
    }

    /// Read up to the destination length of consecutive unsigned integers
    /// directly inside an array. Stop before a different type or the array end.
    ///
    /// # Errors
    /// Return the first malformed integer or earlier reader refusal.
    pub fn read_unsigned(&mut self, out: &mut [u64]) -> Result<usize, Error> {
        if let Some(error) = self.failed {
            return Err(error);
        }
        let mut count = 0;
        while count < out.len() {
            let start = self.at;
            let width = self.run(out.len() - count);
            if width != 0 {
                let bytes = &self.input[start..self.at];
                for (slot, chunk) in out[count..].iter_mut().zip(bytes.chunks_exact(width)) {
                    *slot = match chunk {
                        [a] | [_, a] => u64::from(*a),
                        [_, a, b] => u64::from(u16::from_be_bytes([*a, *b])),
                        [_, first, second, third, fourth] => {
                            u64::from(u32::from_be_bytes([*first, *second, *third, *fourth]))
                        }
                        [_, bytes @ ..] if bytes.len() == 8 => u64::from_be_bytes(
                            *bytes.first_chunk().unwrap_or_else(|| unreachable!()),
                        ),
                        _ => unreachable!(),
                    };
                }
                count += LANES;
                continue;
            }
            if self.track.string.is_some()
                || !self
                    .track
                    .top()
                    .is_some_and(|f| f.shape == Shape::Array && !f.is_full())
                || !matches!(self.input[..self.end].get(start), Some(0..=31))
            {
                break;
            }
            let Some(Event::Unsigned(value)) = self.next_event()? else {
                break;
            };
            out[count] = value;
            count += 1;
        }
        Ok(count)
    }
}

/// Borrowed, validated bytes of exactly one item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Item<'a>(&'a [u8]);

impl<'a> Item<'a> {
    /// The original bytes, including head and any break.
    #[must_use]
    pub fn bytes(self) -> &'a [u8] {
        self.0
    }
}

impl<'a, S: Storage> Reader<'a, S> {
    /// Read a batch into caller storage and return the number of events.
    ///
    /// # Errors
    /// Return the first event refusal. Events remain provisional until finish.
    pub fn batch(&mut self, out: &mut [Event<'a>]) -> Result<usize, Error> {
        let mut n = 0;
        for slot in out {
            let Some(event) = self.next_event()? else {
                break;
            };
            *slot = event;
            n += 1;
        }
        Ok(n)
    }

    /// Consume one value at a value boundary, including tags and descendants.
    /// Return none at an end event or end of input. An end event is consumed.
    ///
    /// # Errors
    /// Return the first reader refusal or the structural validity failure.
    pub fn skip_value(&mut self) -> Result<Option<Item<'a>>, Error> {
        let start = self.at;
        let mut depth = 0usize;
        loop {
            if depth != 0 {
                self.skip_runs();
            }
            match self.next_event()? {
                None | Some(Event::End) if depth == 0 => return Ok(None),
                None => return refuse(Kind::Truncated, self.at),
                Some(Event::Tag(_)) => continue,
                Some(
                    Event::BeginArray(_)
                    | Event::BeginMap(_)
                    | Event::BeginText
                    | Event::BeginBytes,
                ) => depth += 1,
                Some(Event::End) => depth -= 1,
                Some(_) => {}
            }
            if depth == 0 {
                break;
            }
        }
        if let Some(error) = self.verdict {
            return Err(error);
        }
        Ok(Some(Item(&self.input[start..self.at])))
    }

    /// Select a definite text key of a root map. Validate the whole input
    /// even when the requested field comes first.
    ///
    /// # Errors
    /// Return [`Kind::Order`] for another root type or a reader refusal.
    pub fn field(mut self, name: &str) -> Result<Option<Item<'a>>, Error> {
        if !matches!(self.next_event()?, Some(Event::BeginMap(_))) {
            return refuse(Kind::Order, 0);
        }
        let mut result = None;
        while let Some(key) = self.skip_value()? {
            // The key is already validated. A definite text key has one
            // head followed by its exact UTF-8 bytes, at any legal width.
            let selected = key.0.first().is_some_and(|head| {
                (0x60..=0x7b).contains(head)
                    && argument(key.0, 1, head & 31)
                        .is_some_and(|(_, _, body)| &key.0[body..] == name.as_bytes())
            });
            let value = self.skip_value()?;
            if selected {
                result = value;
            }
        }
        self.finish()?;
        Ok(result)
    }
}

/// Reusable scratch for independent items. Each operation resets logical state.
#[derive(Debug, Default)]
pub struct Decoder<S: Storage> {
    track: Track<S>,
}
impl<S: Storage> Decoder<S> {
    /// Reserve each scratch store up to its declared bound.
    ///
    /// # Errors
    /// Return a storage refusal at offset zero.
    pub fn prepare(&mut self, w: crate::Workspace) -> Result<(), Error> {
        self.track.prepare(w).map_err(crate::preparation)
    }
    /// Discard logical state while retaining capacity.
    pub fn reset(&mut self) {
        self.track.reset();
    }
    /// Heap bytes retained outside the decoder object.
    #[must_use]
    pub fn workspace_bytes(&self) -> usize {
        self.track.bytes()
    }
    /// Return all heap storage.
    pub fn release(&mut self) {
        *self = Self::default();
    }
    /// Transcode a complete item, reusing both workspaces. Preserve widths
    /// in general or structural output. Deterministic output normalizes them.
    ///
    /// # Errors
    /// Return the first wire refusal and roll back the destination length.
    pub fn transcode(
        &mut self,
        input: &[u8],
        read: Options,
        encoder: &mut crate::Encoder<S>,
        write: Options,
        out: &mut S::Destination,
    ) -> Result<usize, Error> {
        let mut reader = Reader::<S>::new(input, read)?;
        reader.track.exchange(&mut self.track);
        let result = encoder.write(write, out, |writer| {
            while let Some(event) = reader.next_located()? {
                let width = if write.profile == Profile::Deterministic {
                    Width::Preferred
                } else {
                    event.width
                };
                writer.event_as(&event.event, width)?;
            }
            reader.drain().map(|_| ())
        });
        self.track = reader.track;
        self.reset();
        result
    }

    /// Validate one complete item.
    ///
    /// # Errors
    /// Return the same refusals as [`Reader::finish`].
    pub fn validate<'a>(&mut self, input: &'a [u8], options: Options) -> Result<Item<'a>, Error> {
        self.check(Reader::new(input, options)?)
    }
    /// Validate one item of a sequence, with offsets relative to the supplied slice.
    ///
    /// # Errors
    /// Return the first reader refusal.
    pub fn item<'a>(
        &mut self,
        input: &'a [u8],
        start: usize,
        options: Options,
    ) -> Result<Item<'a>, Error> {
        self.check(Reader::item(input, start, options))
    }
    fn check<'a>(&mut self, mut reader: Reader<'a, S>) -> Result<Item<'a>, Error> {
        reader.track.exchange(&mut self.track);
        let start = reader.at;
        let result = reader.drain().map(|end| Item(&reader.input[start..end]));
        self.track = reader.track;
        self.reset();
        result
    }
}

/// A sequence refusal with a byte offset from the start of the stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StreamError {
    /// Cause of refusal.
    pub kind: Kind,
    /// First offending byte, saturated on position overflow.
    pub offset: u64,
}

/// Whether the last transport chunk ended at a record boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// No pending item.
    Boundary,
    /// A partial item needs more input.
    Incomplete,
}

/// Incremental RFC 8742 reader. Whole records borrow the transport chunk.
/// A split record uses one retained byte buffer bounded by the item limit.
/// Stop using a stream after an error.
#[derive(Debug)]
pub struct Sequence<S: Storage> {
    options: Options,
    base: u64,
    pending: S::Bytes,
    cursor: usize,
    track: Track<S>,
    verdict: Option<Error>,
}

impl<S: Storage> Sequence<S> {
    /// Apply limits independently to each item.
    #[must_use]
    pub fn new(options: Options) -> Self {
        Self {
            options,
            base: 0,
            pending: Default::default(),
            cursor: 0,
            track: Track::default(),
            verdict: None,
        }
    }

    /// Discard pending input and reset the stream position. Keep scratch capacity.
    pub fn reset(&mut self) {
        use crate::storage::Buffer;
        self.pending.clear();
        self.base = 0;
        self.cursor = 0;
        self.track.reset();
        self.verdict = None;
    }

    /// Heap storage retained for split inputs and key checks.
    #[must_use]
    pub fn workspace_bytes(&self) -> usize {
        use crate::storage::Buffer;
        self.pending.heap_bytes() + self.track.bytes()
    }

    /// Deliver complete validated items and their absolute byte positions.
    ///
    /// # Errors
    /// Return the first malformed item, storage failure or position overflow.
    pub fn feed(
        &mut self,
        mut chunk: &[u8],
        mut emit: impl FnMut(u64, Item<'_>),
    ) -> Result<Status, StreamError> {
        use crate::storage::Buffer;
        while !chunk.is_empty() {
            let base = self.base;
            let refused = |kind, at: usize| StreamError {
                kind,
                offset: base.saturating_add(at as u64),
            };
            let staged = self.pending.len();
            let mut take = chunk.len().min(self.options.limits.input - staged);
            if staged != 0 {
                // Only one more byte is known to belong to this item.
                // Bound speculative copies by space we already have.
                self.pending
                    .try_reserve(1)
                    .map_err(|kind| refused(kind, staged))?;
                take = take.min(self.pending.capacity() - staged);
                crate::form::append(&mut self.pending, &chunk[..take])
                    .map_err(|kind| refused(kind, staged))?;
            }
            let input = if staged == 0 {
                &chunk[..take]
            } else {
                &self.pending[..]
            };
            let mut reader = Reader::<S>::item(input, 0, self.options);
            if staged == 0 {
                reader.track.exchange(&mut self.track);
            } else {
                reader.track = core::mem::take(&mut self.track);
            }
            // Resume before the first incomplete event. Track state contains
            // offsets into the same prefix even if the buffer moved.
            reader.at = self.cursor;
            reader.verdict = self.verdict;
            let result = reader.drain();
            self.cursor = reader.at;
            self.verdict = reader.verdict;
            self.track = reader.track;
            match result {
                Ok(end) => {
                    self.base = base
                        .checked_add(end as u64)
                        .ok_or_else(|| refused(Kind::Input, end))?;
                    emit(base, Item(&input[..end]));
                    chunk = &chunk[end - staged..];
                    self.pending.clear();
                    self.track.reset();
                    self.cursor = 0;
                    self.verdict = None;
                }
                Err(Error {
                    kind: Kind::Truncated,
                    ..
                }) => {
                    if input.len() == self.options.limits.input {
                        return Err(refused(Kind::Input, input.len()));
                    }
                    if staged == 0 {
                        crate::form::append(&mut self.pending, &chunk[..take])
                            .map_err(|kind| refused(kind, 0))?;
                    }
                    chunk = &chunk[take..];
                }
                Err(error) => return Err(refused(error.kind, error.offset)),
            }
        }
        Ok(if self.pending.is_empty() {
            Status::Boundary
        } else {
            Status::Incomplete
        })
    }

    /// Signal final EOF.
    ///
    /// # Errors
    /// Return truncation at the end of an unfinished item.
    pub fn finish(&self) -> Result<(), StreamError> {
        if self.pending.is_empty() {
            Ok(())
        } else {
            Err(StreamError {
                kind: Kind::Truncated,
                offset: self.base.saturating_add(self.pending.len() as u64),
            })
        }
    }
}
