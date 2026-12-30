// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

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
pub struct Reader<'a> {
    input: &'a [u8],
    at: usize,
    /// The item reads no byte from here on.
    end: usize,
    /// The input is one item, and nothing may follow it.
    whole: bool,
    options: Options,
    track: Track,
    /// The first validity failure that the structural profile passed.
    verdict: Option<Error>,
    failed: Option<Error>,
    finished: bool,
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

impl<'a> Reader<'a> {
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
        }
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
                self.pass(start, body, || stands_for_itself(&event, body - start))?;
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
        while self.next_located()?.is_some() {}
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
        self.track.keys = None;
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
fn argument(input: &[u8], body: usize, info: u8) -> Option<(Width, u64, usize)> {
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

/// Check that an input is exactly one item of the profile.
///
/// # Errors
/// Return the first refusal. In the structural profile, return the verdict on
/// an item that is well-formed and not valid.
pub fn validate(input: &[u8], options: Options) -> Result<(), Error> {
    Reader::new(input, options)?.finish()
}
