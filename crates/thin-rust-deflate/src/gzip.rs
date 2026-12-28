// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The gzip container (RFC 1952) around DEFLATE streams.
//!
//! A gzip file is a series of members with nothing before, between or after
//! them (§2.2). The decoder decodes every member and checks its trailer: the
//! CRC-32, and `ISIZE` modulo 2^32, so a member above 4 GiB decodes. It skips
//! the optional header fields `FEXTRA`, `FNAME` and `FCOMMENT`, checks
//! `FHCRC`, and refuses a compression method other than 8 and the reserved
//! flags (§2.3.1.2). The caller can bound the length of each skipped field,
//! and [`GzipDecoder::feed_member`] reports each header before the content of
//! its member and stops at the end of the member.
//!
//! The encoder writes one member with `FLG` 0, `MTIME` 0, `XFL` 0 and `OS` 255
//! (unknown), so its bytes carry no time and no host.

mod chunks;
mod index;
pub use chunks::ChunkEncoder;
pub use index::GzipIndex;

use core::fmt;

use alloc::collections::TryReserveError;
use alloc::vec::Vec;

use thin_rust_crc32::Crc32;

use crate::deflate::{self, Deflater, Level, UnfinishedStream};
use crate::error::{Error, ErrorKind};
use crate::inflate::{Callback, FeedError, Inflater, Progress, Sink, SliceSink, Status, VecSink};

/// A destination that adds the bytes it took to a checksum.
struct CheckedSink<'a, S> {
    output: &'a mut S,
    crc: &'a mut Crc32,
}

impl<S: Sink> Sink for CheckedSink<'_, S> {
    fn put(&mut self, bytes: &[u8]) -> usize {
        let n = self.output.put(bytes);
        self.crc.update(&bytes[..n]);
        n
    }

    fn written(&self) -> usize {
        self.output.written()
    }
}

const ID1: u8 = 0x1f;
const ID2: u8 = 0x8b;
const CM_DEFLATE: u8 = 8;
const FHCRC: u8 = 1 << 1;
const FEXTRA: u8 = 1 << 2;
const FNAME: u8 = 1 << 3;
const FCOMMENT: u8 = 1 << 4;
const FRESERVED: u8 = 0xE0;

/// The header the encoder writes: ID1 ID2 CM FLG MTIME(4) XFL OS.
pub(crate) const HEADER: [u8; 10] = [ID1, ID2, CM_DEFLATE, 0, 0, 0, 0, 0, 0, 255];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    /// The fixed ten bytes; `have` gathered so far.
    Fixed {
        have: usize,
    },
    ExtraLength {
        have: usize,
    },
    Extra {
        remaining: u16,
    },
    /// The name, of which `taken` bytes were skipped so far.
    Name {
        taken: u64,
    },
    Comment {
        taken: u64,
    },
    HeaderCrc {
        have: usize,
    },
    Body,
    Trailer {
        have: usize,
    },
    /// After a whole member: the input may end here, or another member begin.
    Boundary,
}

/// What the header of a gzip member states about its optional parts.
///
/// [`GzipDecoder::feed_member`] reports it in [`MemberStatus::Header`]. An
/// optional field is present when its flag is set, even if the field is empty.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemberHeader {
    /// `FLG`, of which only the bits of the three optional fields are kept.
    fields: u8,
    modification_time: bool,
}

impl MemberHeader {
    /// Whether the header has an extra field (`FEXTRA`).
    #[must_use]
    pub const fn has_extra(&self) -> bool {
        self.fields & FEXTRA != 0
    }

    /// Whether the header has a file name (`FNAME`).
    #[must_use]
    pub const fn has_name(&self) -> bool {
        self.fields & FNAME != 0
    }

    /// Whether the header has a comment (`FCOMMENT`).
    #[must_use]
    pub const fn has_comment(&self) -> bool {
        self.fields & FCOMMENT != 0
    }

    /// Whether the header has a modification time: `MTIME` is not zero, the
    /// value that RFC 1952 §2.3.1 reserves for no time.
    #[must_use]
    pub const fn has_modification_time(&self) -> bool {
        self.modification_time
    }
}

/// Why a call that decodes one member at a time returned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemberStatus {
    /// It took all input and gave all output. Go on with more input, or call
    /// [`GzipDecoder::finish`] where there is none.
    NeedsInput,
    /// The output is full. Go on with the rest of the input and more room.
    OutputFull,
    /// The header of a member has ended and was accepted, with its checksum if
    /// it has one. The call took no byte after the header and wrote nothing of
    /// the member's content. The next call begins with the content.
    ///
    /// The limit of [`GzipDecoder::set_limit`] is already fixed for this
    /// member: a value set at this stop applies from the next member.
    Header(MemberHeader),
    /// The member has ended, its trailer was accepted and all its output was
    /// given. The call took no byte after the trailer. The next call begins
    /// with the header of another member.
    End,
}

/// What one call that decodes one member at a time did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemberProgress {
    /// The number of bytes taken from the front of the input.
    pub consumed: usize,
    /// The number of bytes written to the output.
    pub written: usize,
    /// Why the call returned.
    pub status: MemberStatus,
}

/// A gzip decoder that takes its input in chunks of any size.
///
/// Call [`feed`](Self::feed) or [`feed_to_vec`](Self::feed_to_vec) with each
/// chunk, and [`finish`](Self::finish) when the input has ended. Decoded bytes
/// arrive before the checksum of their member is known, so trust them only
/// once `finish` has succeeded.
///
/// To decide about each member before its content is decoded, call
/// [`feed_member`](Self::feed_member) or
/// [`feed_member_to_vec`](Self::feed_member_to_vec) in place of `feed`.
///
/// One decoder reads one file, with all its members. Call
/// [`reset`](Self::reset) before the next file, whether the last one was
/// accepted or refused: the decoder keeps its buffers and the limits. Without
/// it, a second file counts as more members of the first, and an error stays:
/// every later call returns it again.
///
/// ```
/// use thin_rust_deflate::{Error, GzipDecoder, Level, gzip};
///
/// let framed = [gzip::compress(b"one, ", Level::DEFAULT), gzip::compress(b"two", Level::NONE)];
/// let mut decoder = GzipDecoder::new();
/// decoder.set_limit(1000);
/// let mut out = Vec::new();
/// for chunk in framed.concat().chunks(5) {
///     decoder.feed_to_vec(chunk, &mut out)?;
/// }
/// decoder.finish()?;
/// assert_eq!((out.as_slice(), decoder.members()), (b"one, two".as_slice(), 2));
///
/// decoder.reset();
/// out.clear();
/// decoder.feed_to_vec(&gzip::compress(b"next file", Level::DEFAULT), &mut out)?;
/// decoder.finish()?;
/// assert_eq!((out.as_slice(), decoder.members()), (b"next file".as_slice(), 1));
/// # Ok::<(), Error>(())
/// ```
#[derive(Clone)]
pub struct GzipDecoder {
    stage: Stage,
    flags: u8,
    fixed: [u8; 10],
    small: [u8; 8],
    header_crc: Crc32,
    crc: Crc32,
    inflater: Inflater,
    /// Members completed.
    members: u64,
    /// Output of the member in progress.
    member_out: u64,
    /// Output of all completed members.
    completed_out: u64,
    /// Input bytes consumed so far, for error offsets.
    total_in: u64,
    /// Offset of the first byte of the member in progress.
    member_start: u64,
    /// Offset of the first byte of its DEFLATE stream.
    body_start: u64,
    limit: u64,
    extra_limit: u64,
    name_limit: u64,
    comment_limit: u64,
    error: Option<Error>,
}

impl fmt::Debug for GzipDecoder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GzipDecoder")
            .field("stage", &self.stage)
            .field("members", &self.members)
            .field("total_out", &self.total_out())
            .finish_non_exhaustive()
    }
}

/// [`GzipDecoder::new`].
impl Default for GzipDecoder {
    fn default() -> Self {
        Self::new()
    }
}

impl GzipDecoder {
    /// A decoder at the start of the input, without any limit. It allocates the
    /// window of an [`Inflater`].
    #[must_use]
    pub fn new() -> Self {
        Self {
            stage: Stage::Fixed { have: 0 },
            flags: 0,
            fixed: [0; 10],
            small: [0; 8],
            header_crc: Crc32::new(),
            crc: Crc32::new(),
            inflater: Inflater::new(),
            members: 0,
            member_out: 0,
            completed_out: 0,
            total_in: 0,
            member_start: 0,
            body_start: 0,
            limit: u64::MAX,
            extra_limit: u64::MAX,
            name_limit: u64::MAX,
            comment_limit: u64::MAX,
            error: None,
        }
    }

    /// Refuses a file that decodes to more than `limit` bytes, with
    /// [`ErrorKind::LimitExceeded`]. A file of exactly `limit` bytes is
    /// accepted.
    ///
    /// The limit counts the output of all members since the decoder was made or
    /// [`reset`](Self::reset), not of each member. Set it before the first
    /// input: it takes effect at the next member.
    pub const fn set_limit(&mut self, limit: u64) {
        self.limit = limit;
    }

    /// Refuses a member whose extra field is longer than `limit` bytes, with
    /// [`ErrorKind::ExtraLimitExceeded`]. A field of exactly `limit` bytes is
    /// accepted.
    ///
    /// The length is `XLEN`, the bytes after the length field itself. The
    /// refusal comes when `XLEN` has been read, before any byte of the field.
    /// The limit applies to each member on its own. Set it before the header it
    /// is to bound. A new decoder has no limit here, so it accepts the 65,535
    /// bytes that the format can state.
    pub const fn set_extra_limit(&mut self, limit: u64) {
        self.extra_limit = limit;
    }

    /// Refuses a member whose name is longer than `limit` bytes, with
    /// [`ErrorKind::NameLimitExceeded`]. A name of exactly `limit` bytes is
    /// accepted.
    ///
    /// The length leaves out the zero byte that ends the name. The refusal
    /// comes at the first byte past the limit, and nothing after it is read.
    /// The limit applies to each member on its own. Set it before the header it
    /// is to bound. A new decoder has no limit here, and the format states
    /// none.
    pub const fn set_name_limit(&mut self, limit: u64) {
        self.name_limit = limit;
    }

    /// Refuses a member whose comment is longer than `limit` bytes, with
    /// [`ErrorKind::CommentLimitExceeded`]. It counts and refuses as
    /// [`set_name_limit`](Self::set_name_limit) does for a name, and a new
    /// decoder has no limit here either.
    pub const fn set_comment_limit(&mut self, limit: u64) {
        self.comment_limit = limit;
    }

    /// Returns to the start of a file, after success, an error or part of a
    /// file. The limits apply in full to the next file. The counts of members
    /// and bytes return to zero. The limits and the buffers stay, so it
    /// allocates nothing.
    pub const fn reset(&mut self) {
        self.stage = Stage::Fixed { have: 0 };
        self.members = 0;
        self.member_out = 0;
        self.completed_out = 0;
        self.total_in = 0;
        self.member_start = 0;
        self.error = None;
    }

    /// The number of members of the file decoded and checked.
    #[must_use]
    pub const fn members(&self) -> u64 {
        self.members
    }

    /// The number of bytes decoded over all members of the file.
    #[must_use]
    pub const fn total_out(&self) -> u64 {
        self.completed_out + self.member_out
    }

    /// Decodes from `input` to the front of `output`.
    ///
    /// It returns [`Status::NeedsInput`] when it took all input and gave all
    /// output, and [`Status::OutputFull`] when bytes wait for more room. It
    /// never returns [`Status::StreamEnd`], because another member can follow.
    /// To stop at the end of a member, call [`feed_member`](Self::feed_member).
    ///
    /// # Errors
    ///
    /// The first refusal in the input, except [`ErrorKind::Truncated`] and
    /// [`ErrorKind::Empty`], which [`finish`](Self::finish) returns. Bytes
    /// written to `output` in that call are not reported.
    pub fn feed(&mut self, input: &[u8], output: &mut [u8]) -> Result<Progress, Error> {
        self.feed_sink(
            input,
            &mut SliceSink {
                out: output,
                written: 0,
            },
        )
    }

    /// Decodes all of `input` and appends the output to `output`. It always
    /// returns [`Status::NeedsInput`]. Bytes that were appended before an error
    /// stay there. `output` grows as needed, and never to room for more bytes
    /// than the limit admits.
    ///
    /// # Errors
    ///
    /// Those of [`feed`](Self::feed).
    pub fn feed_to_vec(&mut self, input: &[u8], output: &mut Vec<u8>) -> Result<Progress, Error> {
        let room = self.limit.saturating_sub(self.total_out());
        self.feed_sink(input, &mut VecSink::new(output, room))
    }

    /// Decodes from `input` to the front of `output` as [`feed`](Self::feed)
    /// does, and stops where the caller can decide about a member: after its
    /// header, and after its trailer.
    ///
    /// The status is [`MemberStatus::Header`] once for each member, before any
    /// byte of its content is decoded, and [`MemberStatus::End`] once after its
    /// trailer. Each comes from the call that takes the last byte of the header
    /// or trailer, however the input is divided. [`MemberProgress::consumed`]
    /// then ends there: go on with the rest of `input`, or leave it. Where the
    /// input ends with a member, [`finish`](Self::finish) accepts it.
    ///
    /// Calls to this method and to `feed` can take turns on one decoder. A
    /// `feed` after `Header` decodes the content and goes on through later
    /// members. A header or trailer whose last byte a `feed` took is not
    /// reported.
    ///
    /// ```
    /// use thin_rust_deflate::{Error, GzipDecoder, Level, MemberStatus, gzip};
    ///
    /// let first = gzip::compress(b"one", Level::DEFAULT);
    /// let file = [first.as_slice(), &gzip::compress(b"two", Level::DEFAULT)].concat();
    /// let mut decoder = GzipDecoder::new();
    /// decoder.set_name_limit(255);
    /// let (mut taken, mut out, mut room) = (0, Vec::new(), [0; 64]);
    /// loop {
    ///     let progress = decoder.feed_member(&file[taken..], &mut room)?;
    ///     taken += progress.consumed;
    ///     out.extend_from_slice(&room[..progress.written]);
    ///     match progress.status {
    ///         // Nothing of the content is decoded yet.
    ///         MemberStatus::Header(header) => assert!(!header.has_name()),
    ///         // The second member stays unread.
    ///         MemberStatus::End => break,
    ///         MemberStatus::OutputFull => {}
    ///         MemberStatus::NeedsInput => break,
    ///     }
    /// }
    /// decoder.finish()?;
    /// assert_eq!((out.as_slice(), taken), (b"one".as_slice(), first.len()));
    /// # Ok::<(), Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Those of [`feed`](Self::feed).
    pub fn feed_member(
        &mut self,
        input: &[u8],
        output: &mut [u8],
    ) -> Result<MemberProgress, Error> {
        self.feed_member_sink(
            input,
            &mut SliceSink {
                out: output,
                written: 0,
            },
        )
    }

    /// Decodes from `input` and appends the output to `output`, with the stops
    /// of [`feed_member`](Self::feed_member). It never returns
    /// [`MemberStatus::OutputFull`]. `output` grows as in
    /// [`feed_to_vec`](Self::feed_to_vec), and bytes that were appended before
    /// an error stay there.
    ///
    /// # Errors
    ///
    /// Those of [`feed`](Self::feed).
    pub fn feed_member_to_vec(
        &mut self,
        input: &[u8],
        output: &mut Vec<u8>,
    ) -> Result<MemberProgress, Error> {
        let room = self.limit.saturating_sub(self.total_out());
        self.feed_member_sink(input, &mut VecSink::new(output, room))
    }

    /// Stop at the same boundaries as [`Self::feed_member`] and offer
    /// nonempty slices of the decoder window to the sink. Accept a whole
    /// slice with `Ok(())` or none with `Err`. Only accepted bytes enter the
    /// checksum. Output remains provisional until the trailer passes.
    /// [`MemberStatus::OutputFull`] means this call cannot count another piece.
    ///
    /// # Errors
    /// [`FeedError::Decode`] wraps the errors of [`Self::feed_member`].
    /// [`FeedError::Sink`] reports the original error and progress. Resume
    /// with the unconsumed input, even if empty. The first output offered
    /// will be the refused bytes.
    pub fn try_feed_member_with<E>(
        &mut self,
        input: &[u8],
        sink: impl FnMut(&[u8]) -> Result<(), E>,
    ) -> Result<MemberProgress, FeedError<E>> {
        let mut output = Callback::new(sink);
        let progress = self
            .feed_member_sink(input, &mut output)
            .map_err(FeedError::Decode)?;
        output.check(progress.consumed)?;
        Ok(progress)
    }

    fn feed_sink<S: Sink>(&mut self, input: &[u8], output: &mut S) -> Result<Progress, Error> {
        if let Some(error) = self.error {
            return Err(error);
        }
        let result = self.run::<S, false>(input, output);
        self.error = result.err();
        result
    }

    fn feed_member_sink<S: Sink>(
        &mut self,
        input: &[u8],
        output: &mut S,
    ) -> Result<MemberProgress, Error> {
        if let Some(error) = self.error {
            return Err(error);
        }
        let result = self.run::<S, true>(input, output);
        self.error = result.err();
        let Progress {
            consumed,
            written,
            status,
        } = result?;
        let status = match status {
            Status::NeedsInput => MemberStatus::NeedsInput,
            Status::OutputFull => MemberStatus::OutputFull,
            Status::StreamEnd if self.stage == Stage::Body => MemberStatus::Header(MemberHeader {
                fields: self.flags & (FEXTRA | FNAME | FCOMMENT),
                modification_time: self.fixed[4..8] != [0; 4],
            }),
            Status::StreamEnd => MemberStatus::End,
        };
        Ok(MemberProgress {
            consumed,
            written,
            status,
        })
    }

    /// Checks that the input can end here: after a whole member.
    ///
    /// # Errors
    ///
    /// The error of an earlier call, [`ErrorKind::Empty`] when there was no
    /// input, and [`ErrorKind::Truncated`] inside a member.
    pub fn finish(&self) -> Result<(), Error> {
        if let Some(error) = self.error {
            return Err(error);
        }
        let kind = match self.stage {
            Stage::Boundary => return Ok(()),
            Stage::Fixed { have: 0 } if self.members == 0 => ErrorKind::Empty,
            _ => ErrorKind::Truncated,
        };
        Err(Error::new(kind, self.total_in))
    }

    /// Decodes until the input or the room ends. With `STOPS` it also returns
    /// [`Status::StreamEnd`] after each header, in the stage of the body, and
    /// after each trailer. Without it, it never returns that status.
    #[expect(clippy::too_many_lines, reason = "one arm for each stage")]
    fn run<S: Sink, const STOPS: bool>(
        &mut self,
        input: &[u8],
        output: &mut S,
    ) -> Result<Progress, Error> {
        let mut ip = 0;
        let mut written = 0;
        loop {
            match self.stage {
                Stage::Body => {
                    let progress = self
                        .inflater
                        .feed_sink(
                            &input[ip..],
                            &mut CheckedSink {
                                output,
                                crc: &mut self.crc,
                            },
                        )
                        .map_err(|error| {
                            // The inflater knows the room this member has and
                            // counts from the start of its body.
                            let kind = match error.kind() {
                                ErrorKind::LimitExceeded { .. } => {
                                    ErrorKind::LimitExceeded { limit: self.limit }
                                }
                                other => other,
                            };
                            Error::new(kind, self.body_start + error.offset())
                        })?;
                    self.member_out += progress.written as u64;
                    written += progress.written;
                    ip += progress.consumed;
                    self.total_in += progress.consumed as u64;
                    match progress.status {
                        Status::StreamEnd => {
                            // Up to seven trailer bytes were already consumed
                            // into the inflater's bit buffer.
                            let tail = self.inflater.trailing_bytes();
                            self.small[..tail.len()].copy_from_slice(tail);
                            self.stage = Stage::Trailer { have: tail.len() };
                        }
                        status => {
                            return Ok(Progress {
                                consumed: ip,
                                written,
                                status,
                            });
                        }
                    }
                }
                Stage::Trailer { have } => {
                    let n = (8 - have).min(input.len() - ip);
                    self.small[have..have + n].copy_from_slice(&input[ip..ip + n]);
                    ip += n;
                    self.total_in += n as u64;
                    if have + n < 8 {
                        self.stage = Stage::Trailer { have: have + n };
                        return Ok(need_input(ip, written));
                    }
                    self.end_member()?;
                    if STOPS {
                        return Ok(stop(ip, written));
                    }
                }
                _ if ip == input.len() => return Ok(need_input(ip, written)),
                Stage::Boundary => {
                    self.member_start = self.total_in;
                    self.stage = Stage::Fixed { have: 0 };
                }
                Stage::Fixed { have } => {
                    let byte = input[ip];
                    ip += 1;
                    self.total_in += 1;
                    self.fixed[have] = byte;
                    let bad_magic = match have {
                        0 => byte != ID1,
                        1 => byte != ID2,
                        _ => false,
                    };
                    if bad_magic {
                        let kind = if self.members == 0 {
                            ErrorKind::NotGzip
                        } else {
                            ErrorKind::TrailingGarbage
                        };
                        return Err(Error::new(kind, self.member_start));
                    }
                    if have == 2 && byte != CM_DEFLATE {
                        return Err(self.refused(ErrorKind::UnsupportedMethod { method: byte }, 1));
                    }
                    if have == 3 && byte & FRESERVED != 0 {
                        return Err(self.refused(ErrorKind::ReservedFlags { flags: byte }, 1));
                    }
                    if have < 9 {
                        self.stage = Stage::Fixed { have: have + 1 };
                        continue;
                    }
                    self.flags = self.fixed[3];
                    if self.flags & FHCRC != 0 {
                        self.header_crc.reset();
                        self.header_crc.update(&self.fixed);
                    }
                    self.stage = self.after(FEXTRA - 1);
                }
                Stage::ExtraLength { have } => {
                    self.small[have] = input[ip];
                    self.check_header(&input[ip..=ip]);
                    ip += 1;
                    self.total_in += 1;
                    if have == 0 {
                        self.stage = Stage::ExtraLength { have: 1 };
                    } else {
                        let remaining = u16::from_le_bytes([self.small[0], self.small[1]]);
                        let limit = self.extra_limit;
                        if u64::from(remaining) > limit {
                            return Err(self.refused(ErrorKind::ExtraLimitExceeded { limit }, 2));
                        }
                        self.stage = if remaining == 0 {
                            self.after(FEXTRA)
                        } else {
                            Stage::Extra { remaining }
                        };
                    }
                }
                Stage::Extra { remaining } => {
                    let n = usize::from(remaining).min(input.len() - ip);
                    self.check_header(&input[ip..ip + n]);
                    ip += n;
                    self.total_in += n as u64;
                    let left = remaining - n as u16;
                    self.stage = if left == 0 {
                        self.after(FEXTRA)
                    } else {
                        Stage::Extra { remaining: left }
                    };
                }
                Stage::Name { taken } => {
                    let limit = self.name_limit;
                    let kind = ErrorKind::NameLimitExceeded { limit };
                    let (n, ended) = self.skip_text(&input[ip..], taken, limit, kind)?;
                    ip += n;
                    self.stage = if ended {
                        self.after(FNAME)
                    } else {
                        let taken = taken + n as u64;
                        Stage::Name { taken }
                    };
                }
                Stage::Comment { taken } => {
                    let limit = self.comment_limit;
                    let kind = ErrorKind::CommentLimitExceeded { limit };
                    let (n, ended) = self.skip_text(&input[ip..], taken, limit, kind)?;
                    ip += n;
                    self.stage = if ended {
                        self.after(FCOMMENT)
                    } else {
                        let taken = taken + n as u64;
                        Stage::Comment { taken }
                    };
                }
                Stage::HeaderCrc { have } => {
                    self.small[have] = input[ip];
                    ip += 1;
                    self.total_in += 1;
                    if have == 0 {
                        self.stage = Stage::HeaderCrc { have: 1 };
                    } else {
                        let stored = u16::from_le_bytes([self.small[0], self.small[1]]);
                        let computed = (self.header_crc.finalize() & 0xFFFF) as u16;
                        if stored != computed {
                            let kind = ErrorKind::HeaderCrcMismatch { stored, computed };
                            return Err(self.refused(kind, 2));
                        }
                        self.begin_body();
                    }
                }
            }
            // The arm of the body returns or changes the stage, so in that
            // stage the header has just ended.
            if STOPS && self.stage == Stage::Body {
                return Ok(stop(ip, written));
            }
        }
    }

    /// Skips a name or comment of which `taken` bytes were skipped before, up
    /// to and with its zero byte. Returns the bytes taken from `rest` and
    /// whether the field has ended. It looks at one byte past `limit`, which
    /// may be the end of the field, and refuses with `kind` if it is not.
    fn skip_text(
        &mut self,
        rest: &[u8],
        taken: u64,
        limit: u64,
        kind: ErrorKind,
    ) -> Result<(usize, bool), Error> {
        let room = limit.saturating_sub(taken);
        let seen =
            usize::try_from(room).map_or(rest.len(), |room| rest.len().min(room.saturating_add(1)));
        let end = rest[..seen].iter().position(|&byte| byte == 0);
        if end.is_none() && seen as u64 > room {
            return Err(self.refused(kind, taken));
        }
        let n = end.map_or(seen, |zero| zero + 1);
        self.check_header(&rest[..n]);
        self.total_in += n as u64;
        Ok((n, end.is_some()))
    }

    fn check_header(&mut self, bytes: &[u8]) {
        if self.flags & FHCRC != 0 {
            self.header_crc.update(bytes);
        }
    }

    /// A refusal of the field in the last `back` bytes consumed.
    const fn refused(&self, kind: ErrorKind, back: u64) -> Error {
        Error::new(kind, self.total_in - back)
    }

    /// The header stage after the optional field `done` (or after the fixed
    /// header when `done` is below `FEXTRA`).
    fn after(&mut self, done: u8) -> Stage {
        let flags = self.flags;
        if done < FEXTRA && flags & FEXTRA != 0 {
            return Stage::ExtraLength { have: 0 };
        }
        if done < FNAME && flags & FNAME != 0 {
            return Stage::Name { taken: 0 };
        }
        if done < FCOMMENT && flags & FCOMMENT != 0 {
            return Stage::Comment { taken: 0 };
        }
        if flags & FHCRC != 0 {
            return Stage::HeaderCrc { have: 0 };
        }
        self.begin_body();
        self.stage
    }

    fn begin_body(&mut self) {
        self.inflater.reset();
        self.inflater
            .set_limit(self.limit.saturating_sub(self.completed_out));
        self.crc.reset();
        self.member_out = 0;
        self.body_start = self.total_in;
        self.stage = Stage::Body;
    }

    fn end_member(&mut self) -> Result<(), Error> {
        let [c0, c1, c2, c3, s0, s1, s2, s3] = self.small;
        let stored_crc = u32::from_le_bytes([c0, c1, c2, c3]);
        let stored_size = u32::from_le_bytes([s0, s1, s2, s3]);
        let computed_crc = self.crc.finalize();
        let computed_size = self.member_out as u32;
        if stored_crc != computed_crc {
            let kind = ErrorKind::CrcMismatch {
                member: self.members,
                stored: stored_crc,
                computed: computed_crc,
            };
            return Err(self.refused(kind, 8));
        }
        if stored_size != computed_size {
            let kind = ErrorKind::SizeMismatch {
                member: self.members,
                stored: stored_size,
                computed: computed_size,
            };
            return Err(self.refused(kind, 4));
        }
        self.members += 1;
        self.completed_out += self.member_out;
        self.member_out = 0;
        self.stage = Stage::Boundary;
        Ok(())
    }
}

/// All input taken, all output given.
const fn need_input(consumed: usize, written: usize) -> Progress {
    Progress {
        consumed,
        written,
        status: Status::NeedsInput,
    }
}

/// The end of a header or of a member.
const fn stop(consumed: usize, written: usize) -> Progress {
    Progress {
        consumed,
        written,
        status: Status::StreamEnd,
    }
}

/// The decoded bytes of every member of a gzip file, without a limit.
///
/// # Errors
///
/// The first refusal in `data`.
pub fn decompress(data: &[u8]) -> Result<Vec<u8>, Error> {
    decompress_with_limit(data, u64::MAX)
}

/// The decoded bytes of every member of a gzip file, if they are at most
/// `limit`.
///
/// The result begins with room for as many bytes as `data` has, up to `limit`
/// and 64 MiB, and grows as needed. Its capacity is never above `limit`.
///
/// # Errors
///
/// The first refusal in `data`, or [`ErrorKind::LimitExceeded`] at the first
/// byte past the limit.
pub fn decompress_with_limit(data: &[u8], limit: u64) -> Result<Vec<u8>, Error> {
    // Incompressible members need about their input size. Multiplying that
    // estimate retains unused memory without avoiding growth for highly
    // compressed members. Respect a caller's smaller output limit as well.
    let capacity = data
        .len()
        .min(1 << 26)
        .min(usize::try_from(limit).unwrap_or(usize::MAX));
    let mut out = Vec::with_capacity(capacity);
    decompress_into(data, &mut out, limit)?;
    Ok(out)
}

/// Append the decoded bytes of all gzip members to `out`. The limit counts
/// only appended bytes. An output vector with enough room does not grow.
///
/// # Errors
/// Those of [`decompress_with_limit`]. Bytes appended before a refusal remain
/// in `out`, including data from a member whose checksum failed. Save the
/// original length and truncate to it on failure to discard this output.
pub fn decompress_into(data: &[u8], out: &mut Vec<u8>, limit: u64) -> Result<(), Error> {
    let mut decoder = GzipDecoder::new();
    decoder.set_limit(limit);
    decoder.feed_to_vec(data, out)?;
    decoder.finish()
}

const FRAMING: usize = HEADER.len() + 8;

/// An upper bound in bytes on a gzip member for `input_len` bytes at any
/// level, or `None` if the bound exceeds `usize`. Includes the header and
/// trailer. It applies only without explicit flushes.
#[must_use]
pub const fn compress_bound(input_len: usize) -> Option<usize> {
    match deflate::compress_bound(input_len) {
        Some(len) => len.checked_add(FRAMING),
        None => None,
    }
}

/// Reserves space after the current contents of `out` for one member covered
/// by [`compress_bound`]. The contents remain unchanged.
///
/// # Errors
///
/// [`TryReserveError`] if the bound or the new capacity is too large, or
/// allocation fails.
pub fn try_reserve(out: &mut Vec<u8>, input_len: usize) -> Result<(), TryReserveError> {
    deflate::reserve(out, compress_bound(input_len))
}

/// Appends `data` as one complete gzip member at the level of `encoder`.
/// The encoder must be new, restarted or finished. It ends finished and
/// keeps its buffers for the next call. Earlier bytes in `out` are preserved.
/// Use [`Deflater::try_new`] and [`try_reserve`] to allocate before appending.
///
/// # Errors
///
/// [`UnfinishedStream`] if the encoder has taken any bytes or flushed since
/// being made or restarted and has yet to finish. Neither argument changes
/// on refusal.
///
/// # Panics
///
/// If the resulting vector length would exceed `isize::MAX`.
pub fn append_member(
    encoder: &mut Deflater,
    data: &[u8],
    out: &mut Vec<u8>,
) -> Result<(), UnfinishedStream> {
    encoder.begin_member()?;
    write_member(encoder, data, out);
    Ok(())
}

/// `data` as one gzip member at `level`.
///
/// At level zero the only allocation is the result. Other levels allocate
/// the buffers of a [`Deflater`] and grow the result as needed.
#[must_use]
pub fn compress(data: &[u8], level: Level) -> Vec<u8> {
    let mut out = Vec::with_capacity(deflate::output_capacity(data.len(), level, FRAMING));
    write_member(&mut Deflater::for_slice(level), data, &mut out);
    out
}

fn write_member(deflater: &mut Deflater, data: &[u8], out: &mut Vec<u8>) {
    out.extend_from_slice(&HEADER);
    deflater.finish_with(data, out);
    out.extend_from_slice(&Crc32::checksum(data).to_le_bytes());
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
}

#[cfg(all(feature = "std", not(target_family = "wasm")))]
fn run_workers<T: Send>(
    mut jobs: impl Iterator<Item = T>,
    work: impl Fn(T) -> std::io::Result<()> + Sync,
) -> std::io::Result<()> {
    let Some(first) = jobs.next() else {
        return Ok(());
    };
    let work = &work;
    std::thread::scope(|scope| {
        let mut handles = Vec::new();
        for job in jobs {
            handles.push(std::thread::Builder::new().spawn_scoped(scope, move || work(job))?);
        }
        let mut result = work(first);
        for handle in handles {
            let status = handle
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
            result = result.and(status);
        }
        result
    })
}

#[cfg(test)]
mod tests {
    use alloc::vec::Vec;

    use super::{GzipDecoder, HEADER, compress};
    use crate::{ErrorKind, Level};

    /// A member that passes 4 GiB, with its first bytes taken as given: the
    /// trailer holds the size modulo 2^32.
    #[test]
    fn the_size_of_a_member_wraps_at_four_gibibytes() {
        let member = compress(b"ab", Level::NONE);
        let (body, size) = member.split_at(member.len() - 4);
        assert_eq!(size, [2, 0, 0, 0]);
        for (size, accepted) in [([1, 0, 0, 0], true), ([2, 0, 0, 0], false)] {
            let mut decoder = GzipDecoder::new();
            let mut out = Vec::new();
            assert!(decoder.feed_to_vec(&HEADER, &mut out).is_ok());
            decoder.member_out = (1 << 32) - 1;
            assert!(decoder.feed_to_vec(&body[HEADER.len()..], &mut out).is_ok());
            let result = decoder.feed_to_vec(&size, &mut out);
            if accepted {
                assert!(result.is_ok());
                assert_eq!(
                    (decoder.finish(), decoder.total_out()),
                    (Ok(()), (1 << 32) + 1)
                );
            } else {
                let size = ErrorKind::SizeMismatch {
                    member: 0,
                    stored: 2,
                    computed: 1,
                };
                assert_eq!(result.map_err(|error| error.kind()), Err(size));
            }
        }
    }
}
