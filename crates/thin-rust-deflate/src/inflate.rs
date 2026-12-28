// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Raw DEFLATE streams (RFC 1951): the decoder.
//!
//! [`decompress`], [`decompress_with_limit`] and [`decompress_into`] take a
//! whole stream, and an [`Inflater`] takes it in chunks of any size. All decode
//! stored, fixed and dynamic blocks.

use core::fmt;

use alloc::vec;
use alloc::vec::Vec;

use crate::copy::{COPY_SLACK, copy_match};
use crate::error::{Alphabet, Error, ErrorKind};
use crate::huffman::{
    DecodeTable, Kind, TAG_BAD_SYMBOL, TAG_DISTANCE, TAG_END, TAG_LENGTH, TAG_LINK, TAG_LITERAL,
    TAG_PAIR, entry, entry_aux, entry_bits, entry_tag, entry_value,
};
use crate::tables::{
    CODE_LENGTH_ORDER, FIXED_DIST_LENGTHS, FIXED_LITLEN_LENGTHS, LITLEN_SYMBOLS, MAX_CL_CODE_LEN,
    MAX_CODE_LEN, MAX_MATCH, WINDOW,
};

/// Decoded bytes the buffer holds beyond the window before it slides.
const DECODE_ROOM: usize = 3 * WINDOW;
/// The buffer: 32 KiB of history plus the decode room.
const BUF_LEN: usize = WINDOW + DECODE_ROOM;
/// Slide once the free room drops below this and everything is delivered.
const SLIDE_ROOM: usize = 16 * 1024;
/// Primary index widths of the three tables.
const LITLEN_BITS: u32 = 11;
const DIST_BITS: u32 = 8;
const CODE_LENGTH_BITS: u32 = MAX_CL_CODE_LEN as u32;
/// Entries of the largest table of each kind. The alphabets are those of the
/// fixed code, which has every symbol.
const LITLEN_ENTRIES: usize =
    DecodeTable::max_entries(LITLEN_BITS, MAX_CODE_LEN as u32, FIXED_LITLEN_LENGTHS.len());
const DIST_ENTRIES: usize =
    DecodeTable::max_entries(DIST_BITS, MAX_CODE_LEN as u32, FIXED_DIST_LENGTHS.len());
const CODE_LENGTH_ENTRIES: usize = 1 << CODE_LENGTH_BITS;
/// The fixed code has literals of nine bits and distances of five at most.
const FIXED_LITLEN_BITS: u32 = 9;
const FIXED_DIST_BITS: u32 = 5;
/// Output of a dynamic block after which its table gets entries for pairs of
/// literals. A short block never repays that work.
const PAIRS_AFTER: u64 = 1024;

/// Why a call that decodes returned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// It took all input and gave all output. Go on with more input. Where
    /// there is none, an [`Inflater`] has a truncated stream.
    NeedsInput,
    /// The output is full. Go on with the rest of the input and more room.
    OutputFull,
    /// The last block has ended, and all output was given.
    StreamEnd,
}

/// What one call that decodes did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    /// The number of bytes taken from the front of the input.
    pub consumed: usize,
    /// The number of bytes written to the output.
    pub written: usize,
    /// Why the call returned.
    pub status: Status,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    BlockHeader,
    StoredHeader,
    Stored { remaining: u32 },
    DynamicCounts,
    DynamicCodeLengths,
    DynamicLengths,
    Symbols,
    LengthExtra { base: u32, extra: u32 },
    Distance { length: u32 },
    DistanceExtra { length: u32, base: u32, extra: u32 },
    Copy { length: u32, distance: u32 },
    Done,
}

/// Why the decode step returned.
enum Step {
    NeedsInput,
    NeedsRoom,
    Done,
}

/// A decoder refusal or a recoverable interruption by the output sink.
///
/// Structured inspection reports `deflate-feed-decode` with its `cause` or
/// `deflate-feed-sink` with its `cause` and byte counts `consumed` and `accepted`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeedError<E> {
    /// The decoder retains this error until reset.
    Decode(Error),
    /// The sink refused an entire piece. Resume with `&input[consumed..]`,
    /// even if empty, to offer that piece again.
    Sink {
        /// The original sink error.
        error: E,
        /// Bytes taken from the front of this call's input.
        consumed: usize,
        /// Bytes the sink accepted in this call, excluding the refused piece.
        accepted: usize,
    },
}

impl<E: thin_rust_error::StructuredError> thin_rust_error::StructuredError for FeedError<E> {
    thin_rust_error::error_visit! {
        Decode(error) => "deflate-feed-decode" { "cause" => Cause(error) },
        Sink { error, consumed, accepted } => "deflate-feed-sink" {
            "cause" => Cause(error),
            "consumed" => ByteCount(*consumed as u128),
            "accepted" => ByteCount(*accepted as u128),
        },
    }
}

impl<E: fmt::Display> fmt::Display for FeedError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Decode(error) => error.fmt(f),
            Self::Sink {
                error,
                consumed,
                accepted,
            } => write!(
                f,
                "sink refused output after {consumed} input bytes and {accepted} output bytes: {error}"
            ),
        }
    }
}

impl<E: core::error::Error + 'static> core::error::Error for FeedError<E> {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::Decode(error) => Some(error),
            Self::Sink { error, .. } => Some(error),
        }
    }
}

/// Where decoded bytes go.
pub(crate) trait Sink {
    /// Take as many of `bytes` as fit; return how many were taken.
    fn put(&mut self, bytes: &[u8]) -> usize;
    fn written(&self) -> usize;
}

/// Refusing a nonempty piece leaves it pending in the inflater window.
/// The decoder reports output full immediately, before taking more input.
pub(crate) struct Callback<F, E> {
    sink: F,
    accepted: usize,
    error: Option<E>,
}

impl<F, E> Callback<F, E> {
    pub(crate) const fn new(sink: F) -> Self {
        Self {
            sink,
            accepted: 0,
            error: None,
        }
    }

    pub(crate) fn check(self, consumed: usize) -> Result<(), FeedError<E>> {
        match self.error {
            Some(error) => Err(FeedError::Sink {
                error,
                consumed,
                accepted: self.accepted,
            }),
            None => Ok(()),
        }
    }
}

impl<F: FnMut(&[u8]) -> Result<(), E>, E> Sink for Callback<F, E> {
    fn put(&mut self, bytes: &[u8]) -> usize {
        if bytes.is_empty() || bytes.len() > usize::MAX - self.accepted {
            return 0;
        }
        if let Err(error) = (self.sink)(bytes) {
            self.error = Some(error);
            return 0;
        }
        self.accepted += bytes.len();
        bytes.len()
    }

    fn written(&self) -> usize {
        self.accepted
    }
}

pub(crate) struct SliceSink<'a> {
    pub(crate) out: &'a mut [u8],
    pub(crate) written: usize,
}

impl Sink for SliceSink<'_> {
    fn put(&mut self, bytes: &[u8]) -> usize {
        let n = bytes.len().min(self.out.len() - self.written);
        self.out[self.written..self.written + n].copy_from_slice(&bytes[..n]);
        self.written += n;
        n
    }
    fn written(&self) -> usize {
        self.written
    }
}

pub(crate) struct VecSink<'a> {
    out: &'a mut Vec<u8>,
    written: usize,
    /// The most bytes that the limit of the caller still admits.
    room: u64,
}

impl<'a> VecSink<'a> {
    pub(crate) const fn new(out: &'a mut Vec<u8>, room: u64) -> Self {
        Self {
            out,
            written: 0,
            room,
        }
    }
}

impl Sink for VecSink<'_> {
    fn put(&mut self, bytes: &[u8]) -> usize {
        let len = bytes.len();
        if self.out.capacity() - self.out.len() < len {
            // The capacity doubles, but not past what the limit admits.
            let left = self.room.saturating_sub(self.written as u64);
            let left = usize::try_from(left).unwrap_or(usize::MAX);
            let more = self.out.capacity().min(left).max(len);
            self.out.reserve_exact(more);
        }
        self.out.extend_from_slice(bytes);
        self.written += len;
        len
    }
    fn written(&self) -> usize {
        self.written
    }
}

/// A DEFLATE decoder that takes its input in chunks of any size.
///
/// A call never blocks. It reports how much input it took, how much output it
/// gave and, as a [`Status`], what it needs to go on. An error stays: every later call
/// returns it again until [`reset`](Self::reset).
///
/// ```
/// use thin_rust_deflate::{Error, Inflater, Level, Status, deflate};
///
/// let packed = deflate::compress(b"decoded eight bytes at a time", Level::DEFAULT);
/// let mut inflater = Inflater::new();
/// let (mut input, mut room, mut out) = (packed.as_slice(), [0; 8], Vec::new());
/// loop {
///     let progress = inflater.feed(input, &mut room)?;
///     input = &input[progress.consumed..];
///     out.extend_from_slice(&room[..progress.written]);
///     if progress.status == Status::StreamEnd {
///         break;
///     }
///     assert_eq!(progress.status, Status::OutputFull);
/// }
/// assert_eq!(out, b"decoded eight bytes at a time");
/// # Ok::<(), Error>(())
/// ```
#[derive(Clone)]
pub struct Inflater {
    state: State,
    final_block: bool,
    bitbuf: u64,
    nbits: u32,
    litlen: DecodeTable,
    dist: DecodeTable,
    code_length: DecodeTable,
    /// The tables of the fixed code, built with the first fixed block.
    fixed_litlen: DecodeTable,
    fixed_dist: DecodeTable,
    /// Whether the block in progress uses the fixed code.
    fixed: bool,
    /// The output at which the literal table gets its pairs; `u64::MAX` once
    /// nothing is left to do.
    pairs_at: u64,
    /// Offset in the input of the match in progress.
    match_start: u64,
    hlit: usize,
    hdist: usize,
    hclen: usize,
    cl_index: usize,
    cl_lengths: [u8; 19],
    lengths: [u8; 320],
    len_index: usize,
    /// History and pending output; `COPY_SLACK` writable bytes past `BUF_LEN`.
    window: Vec<u8>,
    pos: usize,
    delivered: usize,
    /// Bytes the stream produced before `window[0]`.
    base: u64,
    limit: u64,
    pub(crate) history_limit: u64,
    /// Input bytes consumed by earlier calls.
    total_in: u64,
    error: Option<Error>,
    // A 64-bit lookahead buffer retains at most seven whole bytes after
    // consuming the nonempty end-of-block code and byte alignment.
    trailing: [u8; 7],
    trailing_len: usize,
}

impl fmt::Debug for Inflater {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Inflater")
            .field("state", &self.state)
            .field("total_out", &self.total_out())
            .finish_non_exhaustive()
    }
}

/// [`Inflater::new`].
impl Default for Inflater {
    fn default() -> Self {
        Self::new()
    }
}

impl Inflater {
    /// The most heap memory that a decoder holds at any moment, whatever its
    /// input: its window and its code tables. The decoder itself and the buffers
    /// of the caller are not in it.
    #[must_use]
    pub const fn max_live_heap_bytes() -> usize {
        BUF_LEN
            + COPY_SLACK
            + (LITLEN_ENTRIES
                + DIST_ENTRIES
                + CODE_LENGTH_ENTRIES
                + (1 << FIXED_LITLEN_BITS)
                + (1 << FIXED_DIST_BITS))
                * size_of::<u32>()
    }

    /// A decoder at the start of a stream, without a limit. It allocates its
    /// window of 128 KiB.
    #[must_use]
    pub fn new() -> Self {
        Self {
            state: State::BlockHeader,
            final_block: false,
            bitbuf: 0,
            nbits: 0,
            litlen: DecodeTable::new(LITLEN_BITS),
            dist: DecodeTable::new(DIST_BITS),
            code_length: DecodeTable::new(CODE_LENGTH_BITS),
            fixed_litlen: DecodeTable::new(FIXED_LITLEN_BITS),
            fixed_dist: DecodeTable::new(FIXED_DIST_BITS),
            fixed: false,
            pairs_at: u64::MAX,
            match_start: 0,
            hlit: 0,
            hdist: 0,
            hclen: 0,
            cl_index: 0,
            cl_lengths: [0; 19],
            lengths: [0; 320],
            len_index: 0,
            window: vec![0; BUF_LEN + COPY_SLACK],
            pos: 0,
            delivered: 0,
            base: 0,
            limit: u64::MAX,
            history_limit: WINDOW as u64,
            total_in: 0,
            error: None,
            trailing: [0; 7],
            trailing_len: 0,
        }
    }

    /// Refuses a stream that decodes to more than `limit` bytes, with
    /// [`ErrorKind::LimitExceeded`]. A stream of exactly `limit` bytes is
    /// accepted.
    pub const fn set_limit(&mut self, limit: u64) {
        self.limit = limit;
    }

    /// Returns to the start of a stream. The limit and the buffers stay.
    pub const fn reset(&mut self) {
        // The window and the tables are kept: nothing decoded later reads a
        // window byte before writing it, and every dynamic block builds its own
        // tables.
        self.state = State::BlockHeader;
        self.final_block = false;
        self.bitbuf = 0;
        self.nbits = 0;
        self.pos = 0;
        self.delivered = 0;
        self.base = 0;
        self.total_in = 0;
        self.error = None;
        self.trailing_len = 0;
    }

    /// The number of bytes decoded, with those not yet given.
    #[must_use]
    pub const fn total_out(&self) -> u64 {
        self.base + self.pos as u64
    }

    /// Whether the last block has ended.
    #[must_use]
    pub fn is_done(&self) -> bool {
        self.state == State::Done
    }

    /// Bytes that the decoder took from the input and that lie after the end of
    /// the stream, at most seven. They come before the input that the last call
    /// did not take. Empty until [`is_done`](Self::is_done).
    #[must_use]
    pub fn trailing_bytes(&self) -> &[u8] {
        &self.trailing[..self.trailing_len]
    }

    /// Decodes from `input` to the front of `output`.
    ///
    /// # Errors
    ///
    /// The first refusal in the stream. The end of the input is not an error
    /// here: the caller knows whether more follows. Bytes written to `output`
    /// in that call are not reported.
    pub fn feed(&mut self, input: &[u8], output: &mut [u8]) -> Result<Progress, Error> {
        let mut sink = SliceSink {
            out: output,
            written: 0,
        };
        self.feed_sink(input, &mut sink)
    }

    /// Decodes from `input` and appends the output to `output`. It never
    /// returns [`Status::OutputFull`]. Bytes that were appended before an error
    /// stay there. `output` grows as needed, and never to room for more bytes
    /// than the limit admits.
    ///
    /// # Errors
    ///
    /// Those of [`feed`](Self::feed).
    pub fn feed_to_vec(&mut self, input: &[u8], output: &mut Vec<u8>) -> Result<Progress, Error> {
        let given = self.base + self.delivered as u64;
        let mut sink = VecSink::new(output, self.limit.saturating_sub(given));
        self.feed_sink(input, &mut sink)
    }

    /// Decode into a sink borrowing nonempty slices of the decoder window.
    /// Accept a whole slice with `Ok(())` or none with `Err`. Output is
    /// provisional until the stream ends. [`Status::OutputFull`] means
    /// the next piece would overflow this call's byte count.
    ///
    /// # Errors
    /// [`FeedError::Decode`] wraps the errors of [`Self::feed`].
    /// [`FeedError::Sink`] reports the original error and progress. Resume
    /// with the unconsumed input, even if empty, to retry the refused bytes.
    pub fn try_feed_with<E>(
        &mut self,
        input: &[u8],
        sink: impl FnMut(&[u8]) -> Result<(), E>,
    ) -> Result<Progress, FeedError<E>> {
        let mut output = Callback::new(sink);
        let progress = self
            .feed_sink(input, &mut output)
            .map_err(FeedError::Decode)?;
        output.check(progress.consumed)?;
        Ok(progress)
    }

    pub(crate) fn feed_sink<S: Sink>(
        &mut self,
        input: &[u8],
        sink: &mut S,
    ) -> Result<Progress, Error> {
        if let Some(error) = self.error {
            return Err(error);
        }
        let before = sink.written();
        let mut consumed = 0;
        let result = self.run(input, &mut consumed, sink);
        self.total_in += consumed as u64;
        let status = result.map_err(|kind| {
            let offset = match (kind, self.state) {
                (ErrorKind::LimitExceeded { .. }, State::Copy { .. }) => self.match_start,
                // Bits taken from the input and not yet accepted are given back.
                _ => self.total_in - u64::from(self.nbits.div_ceil(8)),
            };
            let error = Error::new(kind, offset);
            self.error = Some(error);
            error
        })?;
        Ok(Progress {
            consumed,
            written: sink.written() - before,
            status,
        })
    }

    fn run<S: Sink>(
        &mut self,
        input: &[u8],
        ipos: &mut usize,
        sink: &mut S,
    ) -> Result<Status, ErrorKind> {
        loop {
            self.delivered += sink.put(&self.window[self.delivered..self.pos]);
            if self.delivered < self.pos {
                return Ok(Status::OutputFull);
            }
            if self.state == State::Done {
                return Ok(Status::StreamEnd);
            }
            if BUF_LEN - self.pos < SLIDE_ROOM {
                self.slide();
            }
            if let Step::NeedsInput = self.step(input, ipos)? {
                self.delivered += sink.put(&self.window[self.delivered..self.pos]);
                return Ok(if self.delivered < self.pos {
                    Status::OutputFull
                } else {
                    Status::NeedsInput
                });
            }
        }
    }

    // Only snapshots use the shorter buffer. Reconstitute the writable
    // space, including the match-copy slack, before decoding another byte.
    pub(crate) fn pack_history(&mut self) {
        debug_assert_eq!(self.delivered, self.pos);
        self.slide();
        self.window.truncate(self.pos);
        self.window.shrink_to_fit();
    }

    pub(crate) fn unpack_history(&mut self) {
        self.window.resize(BUF_LEN + COPY_SLACK, 0);
    }

    /// Keep the last window of history at the front of the buffer.
    fn slide(&mut self) {
        if self.pos <= WINDOW {
            return;
        }
        let shift = self.pos - WINDOW;
        self.window.copy_within(shift..self.pos, 0);
        self.pos = WINDOW;
        self.delivered -= shift;
        self.base += shift as u64;
    }

    /// The end of the room decoding may write into, and whether it is the
    /// limit (not the buffer) that sets it.
    fn out_end(&self) -> (usize, bool) {
        let budget = self.limit.saturating_sub(self.total_out());
        let room = (BUF_LEN - self.pos) as u64;
        if budget < room {
            (self.pos + budget as usize, true)
        } else {
            (BUF_LEN, false)
        }
    }

    /// No room for another byte: either the limit is reached or the buffer
    /// needs to slide.
    fn out_of_room(&self, limited: bool) -> Result<Step, ErrorKind> {
        if limited {
            Err(ErrorKind::LimitExceeded { limit: self.limit })
        } else {
            Ok(Step::NeedsRoom)
        }
    }

    // --- Careful bit access ------------------------------------------------

    /// Pull whole input bytes until at least `n` bits are buffered.
    #[inline]
    fn ensure(&mut self, n: u32, input: &[u8], ipos: &mut usize) -> bool {
        while self.nbits < n {
            let Some(&byte) = input.get(*ipos) else {
                return false;
            };
            self.bitbuf |= u64::from(byte) << self.nbits;
            self.nbits += 8;
            *ipos += 1;
        }
        true
    }

    #[inline]
    fn bits(&self, n: u32) -> u32 {
        (self.bitbuf & ((1u64 << n) - 1)) as u32
    }

    #[inline]
    fn consume(&mut self, n: u32) {
        self.bitbuf >>= n;
        self.nbits -= n;
    }

    /// Decode the next symbol's table entry without consuming it, pulling
    /// bytes as needed; `None` when the input runs out first. A pair entry
    /// that the buffered bits cannot yet confirm is returned as its first
    /// literal alone.
    fn peek(&mut self, which: Table, input: &[u8], ipos: &mut usize) -> Option<u32> {
        loop {
            let table = match (which, self.fixed) {
                (Table::LiteralLength, false) => &self.litlen,
                (Table::LiteralLength, true) => &self.fixed_litlen,
                (Table::Distance, false) => &self.dist,
                (Table::Distance, true) => &self.fixed_dist,
                (Table::CodeLength, _) => &self.code_length,
            };
            let mut e = table.entries[(self.bitbuf & table.primary_mask()) as usize];
            if entry_tag(e) == TAG_LINK && entry_bits(e) <= self.nbits {
                let width = entry_aux(e);
                let index = (self.bitbuf >> table.primary_bits) & ((1u64 << width) - 1);
                e = table.entries[entry_value(e) as usize + index as usize];
            }
            if entry_tag(e) != TAG_LINK && entry_bits(e) <= self.nbits {
                return Some(e);
            }
            if entry_tag(e) == TAG_PAIR && entry_aux(e) <= self.nbits {
                return Some(entry(entry_aux(e), TAG_LITERAL, 0, entry_value(e) & 0xFF));
            }
            if !self.ensure(self.nbits + 8, input, ipos) {
                return None;
            }
        }
    }

    // --- The state machine ---------------------------------------------------

    #[expect(clippy::too_many_lines, reason = "one arm for each state")]
    fn step(&mut self, input: &[u8], ipos: &mut usize) -> Result<Step, ErrorKind> {
        loop {
            match self.state {
                State::Done => return Ok(Step::Done),
                State::BlockHeader => {
                    if !self.ensure(3, input, ipos) {
                        return Ok(Step::NeedsInput);
                    }
                    let header = self.bits(3);
                    if header >> 1 == 3 {
                        return Err(ErrorKind::InvalidBlockType);
                    }
                    self.final_block = header & 1 == 1;
                    self.consume(3);
                    self.state = match header >> 1 {
                        0 => State::StoredHeader,
                        1 => {
                            self.begin_fixed()?;
                            State::Symbols
                        }
                        _ => State::DynamicCounts,
                    };
                }
                State::StoredHeader => {
                    let partial = self.nbits % 8;
                    self.consume(partial);
                    if !self.ensure(32, input, ipos) {
                        return Ok(Step::NeedsInput);
                    }
                    let len = self.bits(16) as u16;
                    let nlen = (self.bitbuf >> 16) as u16;
                    if len != !nlen {
                        return Err(ErrorKind::StoredLengthMismatch { len, nlen });
                    }
                    self.consume(32);
                    self.state = State::Stored {
                        remaining: u32::from(len),
                    };
                }
                State::Stored { mut remaining } => {
                    let (end, limited) = self.out_end();
                    // Whole bytes still in the bit buffer come first.
                    while remaining > 0 && self.nbits >= 8 && self.pos < end {
                        self.window[self.pos] = self.bits(8) as u8;
                        self.consume(8);
                        self.pos += 1;
                        remaining -= 1;
                    }
                    if self.nbits < 8 {
                        let n = (remaining as usize)
                            .min(input.len() - *ipos)
                            .min(end - self.pos);
                        self.window[self.pos..self.pos + n]
                            .copy_from_slice(&input[*ipos..*ipos + n]);
                        self.pos += n;
                        *ipos += n;
                        remaining -= n as u32;
                    }
                    if remaining == 0 {
                        self.state = self.after_block();
                        continue;
                    }
                    self.state = State::Stored { remaining };
                    if self.pos == end {
                        return self.out_of_room(limited);
                    }
                    return Ok(Step::NeedsInput);
                }
                State::DynamicCounts => {
                    if !self.ensure(14, input, ipos) {
                        return Ok(Step::NeedsInput);
                    }
                    self.hlit = 257 + self.bits(5) as usize;
                    self.hdist = 1 + ((self.bitbuf >> 5) & 31) as usize;
                    self.hclen = 4 + ((self.bitbuf >> 10) & 15) as usize;
                    if self.hlit > LITLEN_SYMBOLS {
                        return Err(ErrorKind::TooManyLengthCodes {
                            count: self.hlit as u16,
                        });
                    }
                    self.consume(14);
                    self.cl_lengths = [0; 19];
                    self.cl_index = 0;
                    self.state = State::DynamicCodeLengths;
                }
                State::DynamicCodeLengths => {
                    while self.cl_index < self.hclen {
                        if !self.ensure(3, input, ipos) {
                            return Ok(Step::NeedsInput);
                        }
                        self.cl_lengths[CODE_LENGTH_ORDER[self.cl_index]] = self.bits(3) as u8;
                        self.consume(3);
                        self.cl_index += 1;
                    }
                    let lengths = self.cl_lengths;
                    self.code_length
                        .build(&lengths, Kind::CodeLength, CODE_LENGTH_ENTRIES)?;
                    self.len_index = 0;
                    self.state = State::DynamicLengths;
                }
                State::DynamicLengths => {
                    let total = self.hlit + self.hdist;
                    while self.len_index < total {
                        let Some(e) = self.peek(Table::CodeLength, input, ipos) else {
                            return Ok(Step::NeedsInput);
                        };
                        if entry_tag(e) != TAG_LITERAL {
                            return Err(ErrorKind::InvalidCode {
                                alphabet: Alphabet::CodeLength,
                            });
                        }
                        let symbol = entry_value(e);
                        let code_bits = entry_bits(e);
                        let extra = match symbol {
                            16 => 2,
                            17 => 3,
                            18 => 7,
                            _ => 0,
                        };
                        if !self.ensure(code_bits + extra, input, ipos) {
                            return Ok(Step::NeedsInput);
                        }
                        let value = (self.bits(code_bits + extra) >> code_bits) as usize;
                        let (fill, count) = match symbol {
                            0..=15 => (symbol as u8, 1),
                            16 => {
                                if self.len_index == 0 {
                                    return Err(ErrorKind::RepeatWithoutPrevious);
                                }
                                (self.lengths[self.len_index - 1], 3 + value)
                            }
                            17 => (0, 3 + value),
                            _ => (0, 11 + value),
                        };
                        if self.len_index + count > total {
                            return Err(ErrorKind::CodeLengthsOverrun);
                        }
                        self.consume(code_bits + extra);
                        self.lengths[self.len_index..self.len_index + count].fill(fill);
                        self.len_index += count;
                    }
                    if self.lengths[256] == 0 {
                        return Err(ErrorKind::MissingEndOfBlock);
                    }
                    let (litlen, dist) = self.lengths[..total].split_at(self.hlit);
                    self.litlen
                        .build(litlen, Kind::LiteralLength, LITLEN_ENTRIES)?;
                    self.dist.build(dist, Kind::Distance, DIST_ENTRIES)?;
                    self.fixed = false;
                    self.pairs_at = self.total_out() + PAIRS_AFTER;
                    self.state = State::Symbols;
                }
                State::Symbols => {
                    if self.total_out() >= self.pairs_at {
                        self.litlen.pair_literals();
                        self.pairs_at = u64::MAX;
                    }
                    crate::kernel::symbols(self, input, ipos)?;
                    if self.state != State::Symbols {
                        continue;
                    }
                    let (end, limited) = self.out_end();
                    let Some(e) = self.peek(Table::LiteralLength, input, ipos) else {
                        return Ok(Step::NeedsInput);
                    };
                    match entry_tag(e) {
                        TAG_LITERAL => {
                            if self.pos >= end {
                                return self.out_of_room(limited);
                            }
                            self.window[self.pos] = entry_value(e) as u8;
                            self.pos += 1;
                            self.consume(entry_bits(e));
                        }
                        TAG_PAIR => {
                            if self.pos + 2 > end {
                                // One literal at a time at the edge of the room.
                                if self.pos >= end {
                                    return self.out_of_room(limited);
                                }
                                self.window[self.pos] = entry_value(e) as u8;
                                self.pos += 1;
                                self.consume(entry_aux(e));
                            } else {
                                let v = entry_value(e);
                                self.window[self.pos] = v as u8;
                                self.window[self.pos + 1] = (v >> 8) as u8;
                                self.pos += 2;
                                self.consume(entry_bits(e));
                            }
                        }
                        TAG_LENGTH => {
                            self.match_start =
                                self.total_in + *ipos as u64 - u64::from(self.nbits.div_ceil(8));
                            self.consume(entry_bits(e));
                            self.state = State::LengthExtra {
                                base: entry_value(e),
                                extra: entry_aux(e),
                            };
                        }
                        TAG_END => {
                            self.consume(entry_bits(e));
                            self.state = self.after_block();
                        }
                        TAG_BAD_SYMBOL => {
                            return Err(ErrorKind::InvalidLengthSymbol {
                                symbol: entry_value(e) as u16,
                            });
                        }
                        _ => {
                            return Err(ErrorKind::InvalidCode {
                                alphabet: Alphabet::LiteralLength,
                            });
                        }
                    }
                }
                State::LengthExtra { base, extra } => {
                    if !self.ensure(extra, input, ipos) {
                        return Ok(Step::NeedsInput);
                    }
                    let length = base + self.bits(extra);
                    self.consume(extra);
                    self.state = State::Distance { length };
                }
                State::Distance { length } => {
                    let Some(e) = self.peek(Table::Distance, input, ipos) else {
                        return Ok(Step::NeedsInput);
                    };
                    check_distance_entry(e)?;
                    self.consume(entry_bits(e));
                    self.state = State::DistanceExtra {
                        length,
                        base: entry_value(e),
                        extra: entry_aux(e),
                    };
                }
                State::DistanceExtra {
                    length,
                    base,
                    extra,
                } => {
                    if !self.ensure(extra, input, ipos) {
                        return Ok(Step::NeedsInput);
                    }
                    let distance = base + self.bits(extra);
                    self.consume(extra);
                    self.check_distance(distance)?;
                    self.state = State::Copy { length, distance };
                }
                State::Copy { length, distance } => {
                    let (end, limited) = self.out_end();
                    let n = (length as usize).min(end - self.pos);
                    if n > 0 {
                        copy_match(&mut self.window, self.pos, distance as usize, n);
                        self.pos += n;
                    }
                    let left = length - n as u32;
                    if left == 0 {
                        self.state = State::Symbols;
                    } else {
                        self.state = State::Copy {
                            length: left,
                            distance,
                        };
                        return self.out_of_room(limited);
                    }
                }
            }
        }
    }

    /// Selects the fixed code and builds its tables if this is the first use.
    fn begin_fixed(&mut self) -> Result<(), ErrorKind> {
        self.fixed = true;
        self.pairs_at = u64::MAX;
        if self.fixed_dist.entries.is_empty() {
            self.fixed_litlen.build(
                &FIXED_LITLEN_LENGTHS,
                Kind::LiteralLength,
                1 << FIXED_LITLEN_BITS,
            )?;
            self.fixed_dist
                .build(&FIXED_DIST_LENGTHS, Kind::Distance, 1 << FIXED_DIST_BITS)?;
        }
        Ok(())
    }

    fn after_block(&mut self) -> State {
        if !self.final_block {
            return State::BlockHeader;
        }
        // Whole bytes left in the bit buffer belong to whatever follows.
        let partial = self.nbits % 8;
        self.consume(partial);
        self.trailing_len = 0;
        while self.nbits >= 8 {
            self.trailing[self.trailing_len] = self.bits(8) as u8;
            self.trailing_len += 1;
            self.consume(8);
        }
        self.bitbuf = 0;
        State::Done
    }

    #[inline]
    fn check_distance(&self, distance: u32) -> Result<(), ErrorKind> {
        let available = self.total_out().min(self.history_limit);
        if u64::from(distance) > available {
            return Err(ErrorKind::DistanceTooFar {
                distance,
                available,
            });
        }
        Ok(())
    }

    /// The fast symbol loop: runs while at least 8 input bytes and a whole
    /// longest match of output room remain, refilling the bit buffer with one
    /// unaligned 64-bit load per symbol so no bit-availability check is needed.
    #[expect(clippy::too_many_lines, reason = "one arm for each kind of entry")]
    #[expect(
        clippy::inline_always,
        reason = "compile the same loop with the calling instruction set"
    )]
    #[inline(always)]
    pub(crate) fn fast_symbols(&mut self, input: &[u8], ipos: &mut usize) -> Result<(), ErrorKind> {
        let (end, _) = self.out_end();
        if end < MAX_MATCH + 2 {
            return Ok(());
        }
        // The pairs of the literal table are due within this many bytes.
        let until_pairs = self.pairs_at.saturating_sub(self.total_out());
        let fast_end =
            usize::try_from(until_pairs).map_or(usize::MAX, |n| self.pos.saturating_add(n));
        let fast_end = fast_end.min(end - (MAX_MATCH + 2));
        let (litlen, dist) = if self.fixed {
            (&self.fixed_litlen, &self.fixed_dist)
        } else {
            (&self.litlen, &self.dist)
        };
        let (lmask, dmask) = (litlen.primary_mask(), dist.primary_mask());
        let (litlen, dist) = (litlen.entries.as_slice(), dist.entries.as_slice());
        let window = self.window.as_mut_slice();
        let mut bitbuf = self.bitbuf;
        let mut nbits = self.nbits;
        let mut pos = self.pos;
        let mut ip = *ipos;
        let result = loop {
            if pos > fast_end {
                break Ok(());
            }
            let Some(chunk) = input.get(ip..).and_then(<[u8]>::first_chunk) else {
                break Ok(());
            };
            bitbuf |= u64::from_le_bytes(*chunk) << nbits;
            let whole = (63 - nbits) >> 3;
            ip += whole as usize;
            nbits += whole << 3;

            let mut e = litlen[(bitbuf & lmask) as usize];
            if entry_tag(e) == TAG_LINK {
                let index = (bitbuf >> LITLEN_BITS) & ((1u64 << entry_aux(e)) - 1);
                e = litlen[entry_value(e) as usize + index as usize];
            }
            match entry_tag(e) {
                TAG_LITERAL => {
                    window[pos] = entry_value(e) as u8;
                    pos += 1;
                }
                TAG_PAIR => {
                    let v = entry_value(e);
                    window[pos] = v as u8;
                    window[pos + 1] = (v >> 8) as u8;
                    pos += 2;
                }
                TAG_LENGTH => {
                    let n = entry_bits(e);
                    bitbuf >>= n;
                    nbits -= n;
                    let extra = entry_aux(e);
                    let length = entry_value(e) + (bitbuf & ((1u64 << extra) - 1)) as u32;
                    bitbuf >>= extra;
                    nbits -= extra;
                    let mut d = dist[(bitbuf & dmask) as usize];
                    if entry_tag(d) == TAG_LINK {
                        let index = (bitbuf >> DIST_BITS) & ((1u64 << entry_aux(d)) - 1);
                        d = dist[entry_value(d) as usize + index as usize];
                    }
                    if let Err(error) = check_distance_entry(d) {
                        break Err(error);
                    }
                    let n = entry_bits(d);
                    bitbuf >>= n;
                    nbits -= n;
                    let extra = entry_aux(d);
                    let distance = entry_value(d) + (bitbuf & ((1u64 << extra) - 1)) as u32;
                    bitbuf >>= extra;
                    nbits -= extra;
                    let available = (self.base + pos as u64).min(self.history_limit);
                    if u64::from(distance) > available {
                        break Err(ErrorKind::DistanceTooFar {
                            distance,
                            available,
                        });
                    }
                    copy_match(window, pos, distance as usize, length as usize);
                    pos += length as usize;
                    continue;
                }
                TAG_END => {
                    let n = entry_bits(e);
                    bitbuf >>= n;
                    nbits -= n;
                    self.bitbuf = bitbuf;
                    self.nbits = nbits;
                    self.state = self.after_block_fast();
                    break Ok(());
                }
                TAG_BAD_SYMBOL => {
                    break Err(ErrorKind::InvalidLengthSymbol {
                        symbol: entry_value(e) as u16,
                    });
                }
                _ => {
                    break Err(ErrorKind::InvalidCode {
                        alphabet: Alphabet::LiteralLength,
                    });
                }
            }
            let n = entry_bits(e);
            bitbuf >>= n;
            nbits -= n;
        };
        if self.state == State::Symbols {
            self.bitbuf = bitbuf;
            self.nbits = nbits;
        }
        // Bits above `nbits` are a copy of the next unconsumed input byte;
        // the careful path requires them clear.
        if self.nbits < 64 {
            self.bitbuf &= (1u64 << self.nbits) - 1;
        }
        self.pos = pos;
        *ipos = ip;
        result
    }

    /// `after_block` for the fast loop, whose bit buffer may hold bits above
    /// `nbits`.
    fn after_block_fast(&mut self) -> State {
        if self.nbits < 64 {
            self.bitbuf &= (1u64 << self.nbits) - 1;
        }
        self.after_block()
    }
}

#[derive(Clone, Copy)]
enum Table {
    LiteralLength,
    Distance,
    CodeLength,
}

/// The decoded bytes of one raw DEFLATE stream, without a limit.
///
/// # Errors
///
/// The first refusal in `data`, and [`ErrorKind::TrailingData`] when bytes
/// follow the stream.
pub fn decompress(data: &[u8]) -> Result<Vec<u8>, Error> {
    let mut out = Vec::new();
    decompress_into(data, &mut out, u64::MAX).map(|()| out)
}

/// The decoded bytes of one raw DEFLATE stream, if they are at most `limit`.
/// The result starts empty and grows as needed. Its capacity is never above
/// `limit`.
///
/// # Errors
///
/// Those of [`decompress`], and [`ErrorKind::LimitExceeded`] at the first byte
/// past the limit.
pub fn decompress_with_limit(data: &[u8], limit: u64) -> Result<Vec<u8>, Error> {
    let mut out = Vec::new();
    decompress_into(data, &mut out, limit)?;
    Ok(out)
}

/// Appends the decoded bytes of one raw DEFLATE stream to `out`, if they are at
/// most `limit`. A vector with room for them does not grow. Bytes that were
/// appended before an error stay there.
///
/// # Errors
///
/// Those of [`decompress_with_limit`].
pub fn decompress_into(data: &[u8], out: &mut Vec<u8>, limit: u64) -> Result<(), Error> {
    let mut inflater = Inflater::new();
    inflater.set_limit(limit);
    let progress = inflater.feed_to_vec(data, out)?;
    if progress.status != Status::StreamEnd {
        return Err(Error::new(ErrorKind::Truncated, data.len() as u64));
    }
    let end = progress.consumed - inflater.trailing_bytes().len();
    if end != data.len() {
        return Err(Error::new(ErrorKind::TrailingData, end as u64));
    }
    Ok(())
}

#[inline]
fn check_distance_entry(e: u32) -> Result<(), ErrorKind> {
    match entry_tag(e) {
        TAG_DISTANCE => Ok(()),
        TAG_BAD_SYMBOL => Err(ErrorKind::InvalidDistanceSymbol {
            symbol: entry_value(e) as u16,
        }),
        _ => Err(ErrorKind::InvalidCode {
            alphabet: Alphabet::Distance,
        }),
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec::Vec;

    use super::{
        CODE_LENGTH_ENTRIES, DIST_ENTRIES, FIXED_DIST_LENGTHS, FIXED_LITLEN_LENGTHS, Inflater,
        LITLEN_ENTRIES,
    };

    /// The most table entries that the header of one block can make the decoder
    /// write: each table is doubled or cleared into place and then written once
    /// more, with a write for each symbol.
    const BLOCK_WORK: usize = 2 * (LITLEN_ENTRIES + DIST_ENTRIES + CODE_LENGTH_ENTRIES)
        + FIXED_LITLEN_LENGTHS.len()
        + FIXED_DIST_LENGTHS.len()
        + 19;
    const _: () = assert!(BLOCK_WORK < 7000);
    /// The most for each byte of input, over the blocks below.
    const BYTE_WORK: usize = 256;

    /// Fields of one to 14 bits, each least significant bit first.
    fn blocks(fields: &[(u32, u32)], len: usize) -> (Vec<u8>, usize) {
        let (mut out, mut acc, mut count, mut blocks) = (Vec::new(), 0, 0, 0);
        while out.len() < len {
            for &(value, bits) in fields {
                acc |= value << count;
                count += bits;
                while count >= 8 {
                    out.push(acc as u8);
                    acc >>= 8;
                    count -= 8;
                }
            }
            blocks += 1;
        }
        (out, blocks)
    }

    /// A dynamic block without output whose tables have their full width: the
    /// end of the block has a code of 11 bits and one distance a code of 8. The
    /// lengths are sent as two runs of zeros, 11 and 8.
    const DYNAMIC: [(u32, u32); 23] = [
        (0, 1),
        (2, 2),
        (0, 5),
        (0, 5),
        (11 - 4, 4),
        // Codes for the lengths 18, 8 and 11, in the order of RFC 1951.
        (0, 3),
        (0, 3),
        (2, 3),
        (0, 3),
        (2, 3),
        (0, 3),
        (0, 3),
        (0, 3),
        (0, 3),
        (0, 3),
        (2, 3),
        (0b01, 2),
        (138 - 11, 7),
        (0b01, 2),
        (118 - 11, 7),
        (0b10, 2),
        (0b00, 2),
        // The end of the block.
        (0, 11),
    ];

    /// The work that input can cause without output does not depend on time or
    /// on the machine: it is counted.
    ///
    /// The count leaves out the pass that makes pairs of literals. It runs once
    /// in a block, and only after `PAIRS_AFTER` bytes of output of that block,
    /// so a block without output never reaches it.
    #[test]
    fn empty_blocks_cause_bounded_work() {
        let fixed = [(0, 1), (1, 2), (0, 7)];
        let alternating = [DYNAMIC.as_slice(), &fixed].concat();
        for fields in [DYNAMIC.as_slice(), &alternating, &fixed] {
            let (input, blocks) = blocks(fields, 1 << 20);
            let mut inflater = Inflater::new();
            let mut out = Vec::new();
            assert!(inflater.feed_to_vec(&input, &mut out).is_ok());
            assert_eq!(out, []);
            let dynamic: usize = [&inflater.litlen, &inflater.dist, &inflater.code_length]
                .map(|table| table.written)
                .iter()
                .sum();
            assert!(dynamic <= blocks * BLOCK_WORK, "{dynamic} in {blocks}");
            assert!(dynamic <= input.len() * BYTE_WORK, "{dynamic}");
            // The fixed tables are built once at most.
            let fixed = inflater.fixed_litlen.written + inflater.fixed_dist.written;
            assert!(fixed <= BLOCK_WORK, "{fixed}");
        }
    }
}

#[cfg(all(test, target_arch = "x86_64"))]
#[test]
fn dispatched_symbols_agree_with_base_on_data_and_refusals() {
    // A fixed block header with five bits of the next code buffered.
    for value in [0, 0x55, 0xff] {
        let mut base = Inflater::new();
        assert!(base.feed(&[3], &mut []).is_ok());
        let mut selected = base.clone();
        let input = [value; 512];
        let (mut a, mut b) = (0, 0);
        let expected = base.fast_symbols(&input, &mut a);
        let actual = crate::kernel::symbols(&mut selected, &input, &mut b);
        assert_eq!((actual, b), (expected, a));
        assert_eq!(selected.state, base.state);
        assert_eq!(selected.bitbuf, base.bitbuf);
        assert_eq!(selected.nbits, base.nbits);
        assert_eq!(&selected.window[..selected.pos], &base.window[..base.pos]);
    }
}
