// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Raw DEFLATE streams (RFC 1951): the encoder.
//!
//! [`compress`] takes a whole slice and a [`Deflater`] takes the input in
//! parts. Both give the same bytes for the same input and level.
//!
//! The matcher follows RFC 1951 §4: hash chains, newest candidates first, a
//! chain length capped by the level, and lazy selection. Every 4096 tokens the
//! symbol counts decide whether a new block pays for its header. Each block is
//! stored, fixed or dynamic, whichever is smallest.

mod dense;
pub use dense::compress_dense;

use core::{fmt, mem};

use alloc::collections::TryReserveError;
use alloc::vec;
use alloc::vec::Vec;

use crate::huffman::{canonical_codes, code_lengths};
use crate::prefix::common_prefix_len;
use crate::tables::{
    CODE_LENGTH_ORDER, DIST_BASE, DIST_EXTRA, DIST_SYMBOLS, END_OF_BLOCK, FIXED_DIST_CODES,
    FIXED_DIST_LENGTHS, FIXED_LITLEN_CODES, FIXED_LITLEN_LENGTHS, LENGTH_BASE, LENGTH_CODE,
    LENGTH_EXTRA, LITLEN_SYMBOLS, MAX_CL_CODE_LEN, MAX_CODE_LEN, MAX_MATCH, MIN_MATCH, WINDOW,
    distance_code,
};

/// A compression level, 0 (stored, no compression) to 9 (slowest, densest).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Level(u8);

impl Level {
    /// Stored blocks only.
    pub const NONE: Self = Self(0);
    /// Greedy matching on short chains.
    pub const FASTEST: Self = Self(1);
    /// The default: lazy matching on moderate chains.
    pub const DEFAULT: Self = Self(6);
    /// Lazy matching on long chains.
    pub const BEST: Self = Self(9);

    /// The level `level`, or `None` above 9.
    #[must_use]
    pub const fn new(level: u8) -> Option<Self> {
        if level <= 9 { Some(Self(level)) } else { None }
    }

    /// The level as a number, 0 to 9.
    #[must_use]
    pub const fn get(self) -> u8 {
        self.0
    }
}

/// [`Level::DEFAULT`].
impl Default for Level {
    fn default() -> Self {
        Self::DEFAULT
    }
}

#[derive(Clone, Copy, Debug)]
struct Params {
    level: Level,
    /// Candidates examined per search.
    max_chain: u32,
    /// A pending match at least this long searches a quarter of the chain.
    good: u32,
    /// Lazy evaluation is tried only for matches shorter than this; 0 is
    /// greedy.
    lazy: u32,
    /// A match this long ends the search.
    nice: u32,
    /// Greedy levels insert only this many positions of a longer match.
    insert_limit: u32,
}

const fn params(level: u8) -> Params {
    let (max_chain, good, lazy, nice, insert_limit) = match level {
        0 => (0, 0, 0, 0, 0),
        1 => (4, 4, 0, 8, 4),
        2 => (8, 4, 0, 16, 8),
        3 => (16, 8, 0, 32, 16),
        4 => (16, 4, 4, 16, u32::MAX),
        5 => (32, 8, 16, 32, u32::MAX),
        6 => (128, 8, 16, 128, u32::MAX),
        7 => (256, 16, 32, 128, u32::MAX),
        8 => (1024, 32, 128, 258, u32::MAX),
        _ => (4096, 32, 258, 258, u32::MAX),
    };
    Params {
        level: Level(level),
        max_chain,
        good,
        lazy,
        nice,
        insert_limit,
    }
}

/// The hashed window: matches are at least this long.
const MIN_HASHED: usize = 4;
/// Lookahead the matcher requires before it decides a position, unless the
/// input is finished: a longest match plus a hashed window.
const MIN_LOOKAHEAD: usize = MAX_MATCH + MIN_HASHED;
/// The window buffer: two windows plus room for the lookahead to run past the
/// slide point.
const SLIDE_AT: usize = 2 * WINDOW;
const BUF_CAP: usize = SLIDE_AT + 2 * MIN_LOOKAHEAD;
/// Bits of the hash.
const HASH_BITS: u32 = 15;
/// The hash of four bytes, read with the first one lowest. The multiplier is
/// the odd integer nearest 2^32 / φ.
#[inline]
const fn hash4(window: [u8; MIN_HASHED]) -> usize {
    (u32::from_le_bytes(window).wrapping_mul(0x9E37_79B1) >> (32 - HASH_BITS)) as usize
}

const HASH_SIZE: usize = 1 << HASH_BITS;
const WMASK: usize = WINDOW - 1;
/// The stream position of the first window byte in a new encoder. It is more
/// than a window, so 0, the value of an empty chain slot, is out of reach of
/// every search.
const FIRST_BASE: u32 = 2 * WINDOW as u32;
/// The highest `base`: every position in the window buffer fits in a `u32`.
const LAST_BASE: u32 = (u32::MAX - BUF_CAP as u32) & !(WMASK as u32);
/// Tokens between block-split checks, and the most a block holds.
const CHECK_INTERVAL: usize = 4096;
const MAX_BLOCK_TOKENS: usize = 8 * CHECK_INTERVAL;
/// At level zero a token is one byte. A full block is emitted once the last
/// byte of the block has the same lookahead as a literal at any other level.
const STORED_CUT: usize = MAX_BLOCK_TOKENS + MIN_LOOKAHEAD - 1;
/// Two blocks must beat one by at least this many bits to split.
const SPLIT_MARGIN: u64 = 64;

const MATCH_FLAG: u32 = 1 << 31;
/// Each run encodes at least one length, so its count cannot exceed this.
const MAX_LENGTH_RUNS: usize = LITLEN_SYMBOLS + DIST_SYMBOLS;

const fn window_capacity(level: Level) -> usize {
    if level.0 == 0 {
        STORED_CUT - 1
    } else {
        BUF_CAP
    }
}

// --- Bit writer ------------------------------------------------------------

#[derive(Debug, Default)]
struct BitWriter {
    acc: u64,
    n: u32,
    /// The output of the caller during a call, and empty between calls.
    out: Vec<u8>,
}

impl BitWriter {
    #[inline]
    fn write(&mut self, bits: u32, count: u32) {
        debug_assert!(count <= 16 && u64::from(bits) >> count == 0);
        self.acc |= u64::from(bits) << self.n;
        self.n += count;
        if self.n >= 32 {
            self.out.extend_from_slice(&(self.acc as u32).to_le_bytes());
            self.acc >>= 32;
            self.n -= 32;
        }
    }

    /// Pad with zero bits to a byte boundary and emit every whole byte.
    fn align(&mut self) {
        while self.n > 0 {
            self.out.push(self.acc as u8);
            self.acc >>= 8;
            self.n = self.n.saturating_sub(8);
        }
        self.acc = 0;
    }

    /// Bits written so far, modulo 8.
    const fn bit_phase(&self) -> u32 {
        self.n % 8
    }

    /// One stored block, whose bytes can span the pending window and new input.
    fn stored(&mut self, first: &[u8], second: &[u8], last: bool) {
        debug_assert!(u16::try_from(first.len() + second.len()).is_ok());
        let len = (first.len() + second.len()) as u16;
        self.write(u32::from(last), 3);
        self.align();
        self.out.extend_from_slice(&len.to_le_bytes());
        self.out.extend_from_slice(&(!len).to_le_bytes());
        self.out.extend_from_slice(first);
        self.out.extend_from_slice(second);
    }
}

// --- Block planning --------------------------------------------------------

/// A dynamic block's codes and their exact header cost.
struct DynamicPlan {
    litlen: [u8; LITLEN_SYMBOLS],
    dist: [u8; DIST_SYMBOLS],
    code_length: [u8; 19],
    /// The run-length coded lengths: (code-length symbol, extra value).
    runs: [(u8, u8); MAX_LENGTH_RUNS],
    n_runs: usize,
    n_lit: usize,
    n_dist: usize,
    n_cl: usize,
    header_bits: u64,
}

impl DynamicPlan {
    fn new(litlen_freq: &[u32; LITLEN_SYMBOLS], dist_freq: &[u32; DIST_SYMBOLS]) -> Self {
        let mut litlen = [0u8; LITLEN_SYMBOLS];
        let mut dist = [0u8; DIST_SYMBOLS];
        code_lengths(litlen_freq, MAX_CODE_LEN, &mut litlen);
        code_lengths(dist_freq, MAX_CODE_LEN, &mut dist);
        let n_lit = 257.max(litlen.iter().rposition(|&l| l > 0).map_or(0, |i| i + 1));
        let n_dist = 1.max(dist.iter().rposition(|&l| l > 0).map_or(0, |i| i + 1));

        let mut runs = [(0u8, 0u8); MAX_LENGTH_RUNS];
        let mut n_runs = 0;
        let mut push_run = |run| {
            runs[n_runs] = run;
            n_runs += 1;
        };
        let mut cl_freq = [0u32; 19];
        let mut sequence = [0u8; MAX_LENGTH_RUNS];
        sequence[..n_lit].copy_from_slice(&litlen[..n_lit]);
        sequence[n_lit..n_lit + n_dist].copy_from_slice(&dist[..n_dist]);
        let sequence = &sequence[..n_lit + n_dist];
        let mut i = 0;
        while i < sequence.len() {
            let value = sequence[i];
            let mut run = sequence[i..].iter().take_while(|&&v| v == value).count();
            i += run;
            if value == 0 {
                while run >= 11 {
                    let n = run.min(138);
                    push_run((18, (n - 11) as u8));
                    run -= n;
                }
                if run >= 3 {
                    push_run((17, (run - 3) as u8));
                    run = 0;
                }
            } else {
                push_run((value, 0));
                run -= 1;
                while run >= 3 {
                    let n = run.min(6);
                    push_run((16, (n - 3) as u8));
                    run -= n;
                }
            }
            for _ in 0..run {
                push_run((value, 0));
            }
        }
        for &(symbol, _) in &runs[..n_runs] {
            cl_freq[usize::from(symbol)] += 1;
        }
        let mut code_length = [0u8; 19];
        code_lengths(&cl_freq, MAX_CL_CODE_LEN, &mut code_length);
        let n_cl = 4.max(
            CODE_LENGTH_ORDER
                .iter()
                .rposition(|&s| code_length[s] > 0)
                .map_or(0, |i| i + 1),
        );
        let mut header_bits = 3 + 5 + 5 + 4 + 3 * n_cl as u64;
        for &(symbol, _) in &runs[..n_runs] {
            header_bits += u64::from(code_length[usize::from(symbol)]);
            header_bits += match symbol {
                16 => 2,
                17 => 3,
                18 => 7,
                _ => 0,
            };
        }
        Self {
            litlen,
            dist,
            code_length,
            runs,
            n_runs,
            n_lit,
            n_dist,
            n_cl,
            header_bits,
        }
    }

    /// Header plus coded symbols, extra bits excluded.
    fn coded_bits(&self, litlen_freq: &[u32], dist_freq: &[u32]) -> u64 {
        self.header_bits
            + symbol_bits(litlen_freq, &self.litlen)
            + symbol_bits(dist_freq, &self.dist)
    }
}

fn symbol_bits(freq: &[u32], lengths: &[u8]) -> u64 {
    freq.iter()
        .zip(lengths)
        .map(|(&f, &l)| u64::from(f) * u64::from(l))
        .sum()
}

fn extra_bits(litlen_freq: &[u32], dist_freq: &[u32]) -> u64 {
    let lengths: u64 = litlen_freq[257..]
        .iter()
        .zip(LENGTH_EXTRA)
        .map(|(&f, e)| u64::from(f) * u64::from(e))
        .sum();
    let dists: u64 = dist_freq
        .iter()
        .zip(DIST_EXTRA)
        .map(|(&f, e)| u64::from(f) * u64::from(e))
        .sum();
    lengths + dists
}

/// `log2(x)` in sixteenths, for `x >= 1`: the integer part from the highest
/// set bit, the fraction linearly from the next four bits. Integer-only, so
/// every target computes the same value.
const fn log2_sixteenths(x: u32) -> u64 {
    let k = x.ilog2();
    let frac = if k >= 4 {
        (x >> (k - 4)) & 15
    } else {
        (x << (4 - k)) & 15
    };
    (k * 16 + frac) as u64
}

/// Estimated coded bits of one alphabet's counts under an ideal code (each
/// symbol at least one bit), in sixteenths of a bit, and the used-symbol
/// count.
fn entropy_sixteenths(freq: &[u32]) -> (u64, u64) {
    let total: u32 = freq.iter().sum();
    if total == 0 {
        return (0, 0);
    }
    let whole = log2_sixteenths(total);
    let mut bits = 0u64;
    let mut used = 0u64;
    for &f in freq {
        if f > 0 {
            bits += u64::from(f) * whole.saturating_sub(log2_sixteenths(f)).max(16);
            used += 1;
        }
    }
    (bits, used)
}

/// Estimated bits of `litlen`/`dist` counts as one dynamic block: the ideal
/// code length of every symbol plus about four header bits per used symbol.
/// Only compares two ways of cutting the same tokens, so it need not be
/// exact — it must be cheap, since it runs every `CHECK_INTERVAL` tokens.
fn dynamic_estimate(litlen: &[u32; LITLEN_SYMBOLS], dist: &[u32; DIST_SYMBOLS]) -> u64 {
    let (lit_bits, lit_used) = entropy_sixteenths(litlen);
    let (dist_bits, dist_used) = entropy_sixteenths(dist);
    // The end-of-block symbol (one occurrence) and the fixed header fields.
    (lit_bits + dist_bits) / 16 + 4 * (lit_used + dist_used + 1) + 64
}

// --- The encoder -----------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stream {
    Ready,
    Writing,
    Finished,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Flush {
    None,
    Sync,
    Finish,
}

/// An attempt to reuse an encoder before the current stream has finished.
/// Structured inspection reports `deflate-unfinished-stream` with no fields.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnfinishedStream;

impl fmt::Display for UnfinishedStream {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("finish the current DEFLATE stream before reusing the encoder")
    }
}

impl core::error::Error for UnfinishedStream {}

impl thin_rust_error::StructuredError for UnfinishedStream {
    fn visit<'error>(&'error self, visitor: &mut dyn thin_rust_error::ErrorVisitor<'error>) {
        visitor.variant("deflate-unfinished-stream");
    }
}

/// A DEFLATE encoder that takes its input in parts.
///
/// Output appends to the caller's vector, preserving its earlier contents.
/// The encoder keeps back input and bits that it cannot place yet,
/// so call [`finish`](Self::finish) to end the stream. Dropping an encoder
/// that has not finished leaves a truncated stream, which a decoder refuses.
///
/// The bytes depend on the input, the level and the places of
/// [`sync_flush`](Self::sync_flush), and not on the division of the input over
/// calls of [`write`](Self::write).
///
/// ```
/// use thin_rust_deflate::{Deflater, Level, deflate, inflate};
///
/// let mut out = Vec::new();
/// let mut encoder = Deflater::new(Level::DEFAULT);
/// encoder.write(b"one part, ", &mut out);
/// encoder.write(b"and one part", &mut out);
/// encoder.finish(&mut out);
/// assert_eq!(out, deflate::compress(b"one part, and one part", Level::DEFAULT));
/// assert_eq!(inflate::decompress(&out).as_deref(), Ok(b"one part, and one part".as_slice()));
/// ```
pub struct Deflater {
    params: Params,
    win: Vec<u8>,
    pos: usize,
    /// Positions below this have been entered into the hash chains.
    inserted: usize,
    /// The position that the chains give to window index 0, a multiple of
    /// `WINDOW`. A slide raises it and leaves the chains alone.
    base: u32,
    /// The latest position of each hash, and before each position the one
    /// with the same hash. A position more than a window back is no entry.
    head: Vec<u32>,
    prev: Vec<u32>,
    /// A match found at `pos − 1`, awaiting the lazy comparison at `pos`.
    pending: Option<(u32, u32)>,
    /// Window index of the first byte of the open block, and of the first
    /// byte not yet covered by a token.
    block_start: usize,
    covered: usize,
    tokens: Vec<u32>,
    litlen_freq: [u32; LITLEN_SYMBOLS],
    dist_freq: [u32; DIST_SYMBOLS],
    /// Counts, token index and window index since the last split check.
    seg_litlen: [u32; LITLEN_SYMBOLS],
    seg_dist: [u32; DIST_SYMBOLS],
    seg_token: usize,
    seg_pos: usize,
    writer: BitWriter,
    total_in: u64,
    stream: Stream,
}

impl fmt::Debug for Deflater {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Deflater")
            .field("total_in", &self.total_in)
            .field("finished", &(self.stream == Stream::Finished))
            .finish_non_exhaustive()
    }
}

impl Deflater {
    /// An encoder at `level` that has taken no input. Level zero allocates
    /// only the buffer of pending bytes. The other levels allocate a window,
    /// hash chains and room for the first 4,096 tokens.
    #[must_use]
    pub fn new(level: Level) -> Self {
        let mut encoder = Self::for_slice(level);
        if level == Level::NONE {
            encoder.win = Vec::with_capacity(window_capacity(level));
        }
        encoder
    }

    /// A complete stored input can supply every byte directly.
    pub(crate) fn for_slice(level: Level) -> Self {
        let mut encoder = Self::empty(level);
        if level != Level::NONE {
            encoder.win = Vec::with_capacity(window_capacity(level));
            encoder.head = vec![0; HASH_SIZE];
            encoder.prev = Vec::with_capacity(WINDOW);
            encoder.tokens = Vec::with_capacity(CHECK_INTERVAL);
        }
        encoder
    }

    /// An encoder with all its working storage reserved. No later operation
    /// allocates except to grow the caller's output vector.
    ///
    /// # Errors
    ///
    /// The first failure to reserve a buffer.
    pub fn try_new(level: Level) -> Result<Self, TryReserveError> {
        let mut encoder = Self::empty(level);
        encoder.win.try_reserve_exact(window_capacity(level))?;
        if level != Level::NONE {
            encoder.head.try_reserve_exact(HASH_SIZE)?;
            encoder.head.resize(HASH_SIZE, 0);
            encoder.prev.try_reserve_exact(WINDOW)?;
            encoder.tokens.try_reserve_exact(MAX_BLOCK_TOKENS)?;
        }
        Ok(encoder)
    }

    /// The most heap space in bytes an encoder at `level` holds across its
    /// buffers. This excludes the encoder itself and the caller's output.
    #[must_use]
    pub const fn max_live_heap_bytes(level: Level) -> usize {
        let words = if level.0 == 0 {
            0
        } else {
            HASH_SIZE + WINDOW + MAX_BLOCK_TOKENS
        };
        window_capacity(level) + words * size_of::<u32>()
    }

    fn empty(level: Level) -> Self {
        Self {
            params: params(level.0),
            win: Vec::new(),
            pos: 0,
            inserted: 0,
            base: FIRST_BASE,
            head: Vec::new(),
            prev: Vec::new(),
            pending: None,
            block_start: 0,
            covered: 0,
            tokens: Vec::new(),
            litlen_freq: [0; LITLEN_SYMBOLS],
            dist_freq: [0; DIST_SYMBOLS],
            seg_litlen: [0; LITLEN_SYMBOLS],
            seg_dist: [0; DIST_SYMBOLS],
            seg_token: 0,
            seg_pos: 0,
            writer: BitWriter::default(),
            total_in: 0,
            stream: Stream::Ready,
        }
    }

    /// Starts a new raw stream at the same level after [`finish`](Self::finish).
    /// Discards the match history and resets the byte count. All allocated
    /// storage stays with the encoder.
    ///
    /// # Errors
    ///
    /// [`UnfinishedStream`] before `finish`, even for an empty stream.
    /// The encoder stays unchanged on refusal.
    pub fn restart(&mut self) -> Result<(), UnfinishedStream> {
        if self.stream != Stream::Finished {
            return Err(UnfinishedStream);
        }
        self.reset_aligned();
        Ok(())
    }

    // Both sync flush and finish drain every token and align the writer.
    fn reset_aligned(&mut self) {
        // Even the last byte of the old buffer must be more than a window
        // behind the next stream. Clear the heads only on position wrap.
        const STEP: u32 = 4 * WINDOW as u32;
        const _: () = assert!(STEP as usize > BUF_CAP + WINDOW);
        self.win.clear();
        self.pos = 0;
        self.inserted = 0;
        if self.base <= LAST_BASE - STEP {
            self.base += STEP;
        } else {
            self.head.fill(0);
            self.base = FIRST_BASE;
        }
        self.block_start = 0;
        self.covered = 0;
        self.seg_pos = 0;
        self.total_in = 0;
        self.stream = Stream::Ready;
    }

    /// The level used for every stream of this encoder.
    #[must_use]
    pub const fn level(&self) -> Level {
        self.params.level
    }

    // The preceding bytes prime only the chains. Each aligned chunk
    // contributes its own bytes to one continuous DEFLATE stream.
    pub(crate) fn chunk(&mut self, history: &[u8], input: &[u8], last: bool, out: &mut Vec<u8>) {
        self.reset_aligned();
        if self.params.level != Level::NONE {
            let start = history.len().saturating_sub(WINDOW);
            self.win.extend_from_slice(&history[start..]);
            self.pos = self.win.len();
            self.block_start = self.pos;
            self.covered = self.pos;
            self.seg_pos = self.pos;
        }
        self.encode(input, if last { Flush::Finish } else { Flush::Sync }, out);
    }

    pub(crate) fn begin_member(&mut self) -> Result<(), UnfinishedStream> {
        if self.stream == Stream::Ready {
            Ok(())
        } else {
            self.restart()
        }
    }

    /// The number of input bytes taken.
    #[must_use]
    pub const fn total_in(&self) -> u64 {
        self.total_in
    }

    /// Takes all of `input` and appends the finished part of the output to
    /// `out`, which can be nothing.
    ///
    /// # Panics
    ///
    /// When the stream has [finished](Self::finish).
    pub fn write(&mut self, input: &[u8], out: &mut Vec<u8>) {
        assert!(self.stream != Stream::Finished, "write after finish");
        if !input.is_empty() {
            self.encode(input, Flush::None, out);
        }
    }

    /// Ends the stream and appends the rest of the output to `out`. A second
    /// call does nothing.
    pub fn finish(&mut self, out: &mut Vec<u8>) {
        if self.stream != Stream::Finished {
            self.finish_with(&[], out);
        }
    }

    pub(crate) fn finish_with(&mut self, input: &[u8], out: &mut Vec<u8>) {
        self.encode(input, Flush::Finish, out);
    }

    /// Appends the output for all input taken so far, so that a decoder can
    /// give every byte of it, and leaves the stream open. An empty stored block
    /// ends the output on a whole byte, which costs four or five bytes. Later
    /// input can still refer to earlier input.
    ///
    /// # Panics
    ///
    /// When the stream has [finished](Self::finish).
    pub fn sync_flush(&mut self, out: &mut Vec<u8>) {
        assert!(self.stream != Stream::Finished, "flush after finish");
        self.encode(&[], Flush::Sync, out);
    }

    fn encode(&mut self, mut input: &[u8], flush: Flush, out: &mut Vec<u8>) {
        // The output goes straight to the end of `out`.
        mem::swap(out, &mut self.writer.out);
        self.stream = Stream::Writing;
        self.total_in += input.len() as u64;
        if self.params.level == Level::NONE {
            self.store(input, flush);
        } else {
            while !input.is_empty() {
                let n = input.len().min(BUF_CAP - self.win.len());
                self.win.extend_from_slice(&input[..n]);
                let chain_len = self.win.len().min(WINDOW);
                if self.prev.len() < chain_len {
                    self.prev.resize(chain_len, 0);
                }
                input = &input[n..];
                self.compress(false);
            }
            if flush != Flush::None {
                self.compress(true);
                if let Some((len, dist)) = self.pending.take() {
                    self.emit_match(len, dist);
                }
                self.flush_block(self.tokens.len(), flush == Flush::Finish);
            }
        }
        match flush {
            Flush::None => {}
            Flush::Sync => self.writer.stored(&[], &[], false),
            Flush::Finish => {
                self.writer.align();
                self.stream = Stream::Finished;
            }
        }
        mem::swap(out, &mut self.writer.out);
    }

    /// Level zero has no match history. Keep only bytes for which a block
    /// boundary is still pending. A flush lifts the lookahead requirement.
    fn store(&mut self, mut input: &[u8], flush: Flush) {
        let cut = if flush == Flush::None {
            STORED_CUT
        } else {
            MAX_BLOCK_TOKENS
        };
        while self.win.len() + input.len() >= cut {
            let held = self.win.len().min(MAX_BLOCK_TOKENS);
            let (direct, rest) = input.split_at(MAX_BLOCK_TOKENS - held);
            self.writer.stored(&self.win[..held], direct, false);
            self.win.drain(..held);
            input = rest;
        }
        if flush == Flush::None {
            self.win.extend_from_slice(input);
        } else if flush == Flush::Finish || !self.win.is_empty() || !input.is_empty() {
            self.writer.stored(&self.win, input, flush == Flush::Finish);
            self.win.clear();
        }
    }

    // --- Matching ----------------------------------------------------------

    fn compress(&mut self, finishing: bool) {
        loop {
            if self.pos >= SLIDE_AT {
                self.slide();
            }
            if self.pos >= self.win.len()
                || (!finishing && self.win.len() - self.pos < MIN_LOOKAHEAD)
            {
                return;
            }
            let p = self.pos;
            if let Some((prev_len, prev_dist)) = self.pending {
                let (len, dist) = if prev_len < self.params.lazy {
                    self.search(p, prev_len)
                } else {
                    self.insert_through(p + 1);
                    (0, 0)
                };
                if len > prev_len {
                    let literal = self.win[p - 1];
                    self.emit_literal(literal);
                    self.pending = Some((len, dist));
                    self.pos = p + 1;
                } else {
                    self.pending = None;
                    self.emit_match(prev_len, prev_dist);
                    let next = p - 1 + prev_len as usize;
                    self.insert_through(next);
                    self.pos = next;
                }
                continue;
            }
            if p.is_multiple_of(64) && self.literal_run(finishing) {
                continue;
            }
            let (len, dist) = self.search(p, 0);
            if len == 0 {
                let literal = self.win[p];
                self.emit_literal(literal);
                self.pos = p + 1;
            } else if len >= self.params.lazy {
                self.emit_match(len, dist);
                let next = p + len as usize;
                if len > self.params.insert_limit {
                    self.inserted = self.inserted.max(next);
                } else {
                    self.insert_through(next);
                }
                self.pos = next;
            } else {
                self.pending = Some((len, dist));
                self.pos = p + 1;
            }
        }
    }

    // A stretch without a repeated four-byte key cannot have any matches
    // under the normal parser. Keep the exact chains for later matches,
    // stopping before a possible match or the next block decision.
    fn literal_run(&mut self, finishing: bool) -> bool {
        let start = self.pos;
        let lookahead = if finishing { MIN_HASHED } else { MIN_LOOKAHEAD };
        let end = (self.win.len() + 1)
            .saturating_sub(lookahead)
            .min(SLIDE_AT)
            .min(start + CHECK_INTERVAL - (self.tokens.len() - self.seg_token));
        if self.inserted != start || end < start + 32 {
            return false;
        }
        let mut p = start;
        'run: while p < end {
            let Some(key) = self.win[p..].first_chunk::<MIN_HASHED>() else {
                break;
            };
            let h = hash4(*key);
            let here = self.base + p as u32;
            let oldest = here - WINDOW as u32;
            let mut candidate = self.head[h];
            let mut probes = 0;
            while candidate >= oldest {
                if probes == 4 {
                    break 'run;
                }
                probes += 1;
                let c = (candidate - self.base) as usize;
                if self.win[c..].starts_with(key) {
                    break 'run;
                }
                candidate = self.prev[c & WMASK];
            }
            self.insert_one(p, h);
            p += 1;
        }
        if p == start {
            return false;
        }
        for &byte in &self.win[start..p] {
            self.litlen_freq[usize::from(byte)] += 1;
            self.seg_litlen[usize::from(byte)] += 1;
        }
        self.tokens
            .extend(self.win[start..p].iter().copied().map(u32::from));
        self.pos = p;
        self.covered = p;
        if self.tokens.len() - self.seg_token == CHECK_INTERVAL {
            self.check_block_split();
        }
        true
    }

    /// Enter every position below `limit` that has a whole hashed window
    /// into the chains.
    #[inline(always)]
    fn insert_through(&mut self, limit: usize) {
        let limit = limit.min((self.win.len() + 1).saturating_sub(MIN_HASHED));
        if self.inserted >= limit {
            return;
        }
        let Some(head) = self.head.first_chunk_mut::<HASH_SIZE>() else {
            return;
        };
        // The slots of `prev` are a ring: one run ends where it wraps.
        while self.inserted < limit {
            let q = self.inserted;
            let slot = q & WMASK;
            let run = (limit - q).min(WINDOW - slot);
            let links = &mut self.prev[slot..slot + run];
            let windows = self.win[q..q + run + MIN_HASHED - 1].array_windows();
            for ((link, window), entry) in links.iter_mut().zip(windows).zip(self.base + q as u32..)
            {
                *link = mem::replace(&mut head[hash4(*window)], entry);
            }
            self.inserted = q + run;
        }
    }

    /// Enter position `q` (the next uninserted one) with hash `h`.
    #[inline(always)]
    fn insert_one(&mut self, q: usize, h: usize) {
        debug_assert_eq!(q, self.inserted);
        self.prev[q & WMASK] = self.head[h];
        self.head[h] = self.base + q as u32;
        self.inserted = q + 1;
    }

    /// The longest match at `p` longer than `shorter_than_this`, as
    /// `(length, distance)`, or `(0, 0)`; enters `p` into the chains.
    #[inline(always)]
    fn search(&mut self, p: usize, shorter_than_this: u32) -> (u32, u32) {
        let Some(&window) = self.win[p..].first_chunk() else {
            return (0, 0);
        };
        let max = MAX_MATCH.min(self.win.len() - p);
        // Positions before `p` a lazy step skipped are entered first.
        if self.inserted < p {
            self.insert_through(p);
        }
        let h = hash4(window);
        let mut candidate = self.head[h];
        let here = self.base + p as u32;
        let oldest = here - WINDOW as u32;
        // Most positions in an incompressible stream have no live hash-chain
        // predecessor. Avoid setting up the bounded match walk for those bytes.
        if candidate < oldest {
            if self.inserted == p {
                self.insert_one(p, h);
            }
            return (0, 0);
        }
        let mut chain = self.params.max_chain;
        if shorter_than_this >= self.params.good {
            chain = (chain / 4).max(1);
        }
        let nice = (self.params.nice as usize).min(max);
        let mut best_len = (shorter_than_this as usize).max(MIN_MATCH);
        let mut best_dist = 0usize;
        while candidate >= oldest && chain > 0 {
            let slot = candidate as usize & WMASK;
            if candidate >= here {
                // `p` itself, entered earlier by a skipped lazy step.
                candidate = self.prev[slot];
                chain -= 1;
                continue;
            }
            let c = (candidate - self.base) as usize;
            if best_len < max
                && self.win[c + best_len] == self.win[p + best_len]
                && self.win[c] == self.win[p]
            {
                let len = common_prefix_len(&self.win[c..c + max], &self.win[p..p + max]);
                if len > best_len {
                    best_len = len;
                    best_dist = p - c;
                    if len >= nice {
                        break;
                    }
                }
            }
            candidate = self.prev[slot];
            chain -= 1;
        }
        // Enter `p` after the walk: during it, `prev[p & WMASK]` still links
        // the position one window back, which the walk may visit.
        if self.inserted == p {
            self.insert_one(p, h);
        }
        if best_dist == 0 {
            (0, 0)
        } else {
            (best_len as u32, best_dist as u32)
        }
    }

    /// Discard the older window: flush the block if its bytes would go, move
    /// the newer half down, and raise the position of the window. The chains
    /// hold positions in the stream, so they stay as they are.
    fn slide(&mut self) {
        if self.block_start < WINDOW {
            self.flush_block(self.tokens.len(), false);
        }
        self.win.copy_within(WINDOW.., 0);
        self.win.truncate(self.win.len() - WINDOW);
        self.pos -= WINDOW;
        self.block_start -= WINDOW;
        self.covered -= WINDOW;
        self.seg_pos -= WINDOW;
        self.inserted = self.inserted.saturating_sub(WINDOW);
        if self.base == LAST_BASE {
            self.rebase();
        }
        self.base += WINDOW as u32;
    }

    /// Start the positions again from `FIRST_BASE`, once in almost 4 GiB of
    /// input. An entry out of reach becomes one that is still out of reach.
    #[cold]
    fn rebase(&mut self) {
        let shift = self.base - FIRST_BASE;
        for slot in self.head.iter_mut().chain(&mut self.prev) {
            *slot = slot.saturating_sub(shift);
        }
        self.base = FIRST_BASE;
    }

    // --- Tokens and blocks -------------------------------------------------

    #[inline(always)]
    fn emit_literal(&mut self, byte: u8) {
        self.litlen_freq[usize::from(byte)] += 1;
        self.seg_litlen[usize::from(byte)] += 1;
        self.covered += 1;
        self.push_token(u32::from(byte));
    }

    #[inline(always)]
    fn emit_match(&mut self, len: u32, dist: u32) {
        let lsym = 257 + usize::from(LENGTH_CODE[len as usize - 3]);
        let dsym = distance_code(dist);
        self.litlen_freq[lsym] += 1;
        self.seg_litlen[lsym] += 1;
        self.dist_freq[dsym] += 1;
        self.seg_dist[dsym] += 1;
        self.covered += len as usize;
        self.push_token(MATCH_FLAG | ((len - 3) << 16) | (dist - 1));
    }

    #[inline(always)]
    fn push_token(&mut self, token: u32) {
        // Double only when another token arrives. The last doubling reaches
        // MAX_BLOCK_TOKENS, at which point a block is always emitted.
        if self.tokens.len() == self.tokens.capacity() {
            self.tokens.reserve_exact(self.tokens.len());
        }
        self.tokens.push(token);
        if self.tokens.len() - self.seg_token >= CHECK_INTERVAL {
            self.check_block_split();
        }
    }

    /// Rare block planning stays outside the per-token update path.
    #[cold]
    fn check_block_split(&mut self) {
        let n = self.tokens.len();
        if n >= MAX_BLOCK_TOKENS {
            self.flush_block(n, false);
            return;
        }
        if self.seg_token > 0 {
            let mut before_lit = self.litlen_freq;
            let mut before_dist = self.dist_freq;
            for (b, s) in before_lit.iter_mut().zip(&self.seg_litlen) {
                *b -= s;
            }
            for (b, s) in before_dist.iter_mut().zip(&self.seg_dist) {
                *b -= s;
            }
            let whole = dynamic_estimate(&self.litlen_freq, &self.dist_freq);
            let split = dynamic_estimate(&before_lit, &before_dist)
                + dynamic_estimate(&self.seg_litlen, &self.seg_dist);
            if split + SPLIT_MARGIN < whole {
                self.flush_block(self.seg_token, false);
            }
        }
        self.seg_token = self.tokens.len();
        self.seg_pos = self.covered;
        self.seg_litlen = [0; LITLEN_SYMBOLS];
        self.seg_dist = [0; DIST_SYMBOLS];
    }

    /// Emit the first `count` tokens as one block.
    fn flush_block(&mut self, count: usize, final_block: bool) {
        let whole = count == self.tokens.len();
        let (mut litlen_freq, dist_freq) = if whole {
            (self.litlen_freq, self.dist_freq)
        } else {
            let mut l = self.litlen_freq;
            let mut d = self.dist_freq;
            for (b, s) in l.iter_mut().zip(&self.seg_litlen) {
                *b -= s;
            }
            for (b, s) in d.iter_mut().zip(&self.seg_dist) {
                *b -= s;
            }
            (l, d)
        };
        let block_end = if whole { self.covered } else { self.seg_pos };
        if count == 0 && !final_block {
            self.block_start = block_end;
            return;
        }
        litlen_freq[usize::from(END_OF_BLOCK)] = 1;
        let raw_len = block_end - self.block_start;

        let extra = extra_bits(&litlen_freq, &dist_freq);
        let plan = DynamicPlan::new(&litlen_freq, &dist_freq);
        let dynamic_bits = plan.coded_bits(&litlen_freq, &dist_freq) + extra;
        let fixed_bits = 3
            + symbol_bits(&litlen_freq, &FIXED_LITLEN_LENGTHS)
            + symbol_bits(&dist_freq, &FIXED_DIST_LENGTHS)
            + extra;
        let stored_bits = self.stored_bits(raw_len);
        let bfinal = u32::from(final_block);

        if stored_bits < dynamic_bits && stored_bits < fixed_bits {
            self.write_stored(self.block_start, raw_len, final_block);
        } else if dynamic_bits <= fixed_bits {
            self.writer.write(bfinal | (2 << 1), 3);
            self.write_dynamic_header(&plan);
            let mut litlen_codes = [0u16; LITLEN_SYMBOLS];
            let mut dist_codes = [0u16; DIST_SYMBOLS];
            canonical_codes(&plan.litlen, &mut litlen_codes);
            canonical_codes(&plan.dist, &mut dist_codes);
            self.write_tokens(count, &litlen_codes, &plan.litlen, &dist_codes, &plan.dist);
        } else {
            self.writer.write(bfinal | (1 << 1), 3);
            self.write_tokens(
                count,
                &FIXED_LITLEN_CODES,
                &FIXED_LITLEN_LENGTHS,
                &FIXED_DIST_CODES,
                &FIXED_DIST_LENGTHS,
            );
        }

        // Drop the emitted tokens; what remains is the last segment.
        self.tokens.drain(..count);
        if whole {
            self.litlen_freq = [0; LITLEN_SYMBOLS];
            self.dist_freq = [0; DIST_SYMBOLS];
            self.seg_litlen = [0; LITLEN_SYMBOLS];
            self.seg_dist = [0; DIST_SYMBOLS];
            self.seg_pos = self.covered;
        } else {
            self.litlen_freq = self.seg_litlen;
            self.dist_freq = self.seg_dist;
        }
        self.seg_token = 0;
        self.block_start = block_end;
    }

    /// Exact bits of `len` raw bytes as stored blocks from the current bit
    /// position.
    fn stored_bits(&self, len: usize) -> u64 {
        let pieces = len.div_ceil(65_535).max(1) as u64;
        let first_pad = u64::from((8 - (self.writer.bit_phase() + 3) % 8) % 8);
        first_pad + 3 + (pieces - 1) * 8 + pieces * 32 + 8 * len as u64
    }

    fn write_stored(&mut self, start: usize, len: usize, final_block: bool) {
        let mut offset = 0;
        loop {
            let n = (len - offset).min(65_535);
            let last = offset + n == len;
            self.writer.stored(
                &self.win[start + offset..start + offset + n],
                &[],
                final_block && last,
            );
            offset += n;
            if last {
                break;
            }
        }
    }

    fn write_dynamic_header(&mut self, plan: &DynamicPlan) {
        self.writer.write((plan.n_lit - 257) as u32, 5);
        self.writer.write((plan.n_dist - 1) as u32, 5);
        self.writer.write((plan.n_cl - 4) as u32, 4);
        for &symbol in &CODE_LENGTH_ORDER[..plan.n_cl] {
            self.writer.write(u32::from(plan.code_length[symbol]), 3);
        }
        let mut cl_codes = [0u16; 19];
        canonical_codes(&plan.code_length, &mut cl_codes);
        for &(symbol, extra) in &plan.runs[..plan.n_runs] {
            let s = usize::from(symbol);
            self.writer
                .write(u32::from(cl_codes[s]), u32::from(plan.code_length[s]));
            match symbol {
                16 => self.writer.write(u32::from(extra), 2),
                17 => self.writer.write(u32::from(extra), 3),
                18 => self.writer.write(u32::from(extra), 7),
                _ => {}
            }
        }
    }

    fn write_tokens(
        &mut self,
        count: usize,
        litlen_codes: &[u16],
        litlen_lengths: &[u8],
        dist_codes: &[u16],
        dist_lengths: &[u8],
    ) {
        let writer = &mut self.writer;
        for &token in &self.tokens[..count] {
            if token & MATCH_FLAG == 0 {
                let s = token as usize;
                writer.write(u32::from(litlen_codes[s]), u32::from(litlen_lengths[s]));
                continue;
            }
            let len = ((token >> 16) & 0xFF) + 3;
            let dist = (token & 0xFFFF) + 1;
            let li = usize::from(LENGTH_CODE[len as usize - 3]);
            let ls = 257 + li;
            writer.write(u32::from(litlen_codes[ls]), u32::from(litlen_lengths[ls]));
            writer.write(
                len - u32::from(LENGTH_BASE[li]),
                u32::from(LENGTH_EXTRA[li]),
            );
            let ds = distance_code(dist);
            writer.write(u32::from(dist_codes[ds]), u32::from(dist_lengths[ds]));
            writer.write(dist - u32::from(DIST_BASE[ds]), u32::from(DIST_EXTRA[ds]));
        }
        let eob = usize::from(END_OF_BLOCK);
        writer.write(u32::from(litlen_codes[eob]), u32::from(litlen_lengths[eob]));
    }
}

/// An upper bound in bytes on one raw stream of `input_len` bytes at any
/// level, or `None` if the bound exceeds `usize`. The bound includes the
/// final block. It applies only without [`Deflater::sync_flush`].
#[must_use]
pub const fn compress_bound(input_len: usize) -> Option<usize> {
    // Every nonfinal cut spans at least CHECK_INTERVAL input bytes. Even
    // a window slide cuts only when it would discard part of the block,
    // which then spans at least WINDOW bytes. A coded block costs at most
    // the stored alternative. Each stored piece adds at most 42 bits (three
    // header bits, up to seven pad bits and two lengths of sixteen bits).
    // Both divisors exceed twelve, so the overhead fits in usize.
    let pieces = 1 + input_len / CHECK_INTERVAL + input_len / 65_535;
    input_len.checked_add(6 * pieces)
}

/// Reserves space after the current contents of `out` for the entire raw
/// stream covered by [`compress_bound`]. The contents remain unchanged.
///
/// # Errors
///
/// [`TryReserveError`] if the bound or the new capacity is too large, or
/// allocation fails.
pub fn try_reserve(out: &mut Vec<u8>, input_len: usize) -> Result<(), TryReserveError> {
    reserve(out, compress_bound(input_len))
}

pub(crate) fn reserve(out: &mut Vec<u8>, bound: Option<usize>) -> Result<(), TryReserveError> {
    // Even an empty Vec<u8> cannot hold usize::MAX bytes. Let Vec report
    // its capacity overflow for an unrepresentable bound too.
    out.try_reserve_exact(bound.unwrap_or(usize::MAX))
}

/// Stored output has a known length. Limit the first allocation for other
/// levels because a large input may compress to very few bytes.
pub(crate) fn output_capacity(len: usize, level: Level, framing: usize) -> usize {
    if level == Level::NONE {
        len + 5 * (1 + len / MAX_BLOCK_TOKENS) + framing
    } else {
        (len / 2 + 64).min(64 * 1024 + 64)
    }
}

/// `data` as one raw DEFLATE stream at `level`.
///
/// At level zero the only allocation is the result. Other levels allocate
/// the buffers of a [`Deflater`] and grow the result as needed.
///
/// ```
/// use thin_rust_deflate::{Level, deflate, inflate};
///
/// let packed = deflate::compress(&[7; 1000], Level::BEST);
/// assert!(packed.len() < 20);
/// assert_eq!(inflate::decompress(&packed), Ok(vec![7; 1000]));
/// ```
#[must_use]
pub fn compress(data: &[u8], level: Level) -> Vec<u8> {
    let mut out = Vec::with_capacity(output_capacity(data.len(), level, 0));
    Deflater::for_slice(level).finish_with(data, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The positions start again in the middle of a stream, and the stream is
    /// the one of an encoder whose positions do not. The input repeats at
    /// almost a whole window, so the chains matter across each slide.
    #[test]
    fn positions_start_again_without_a_change_of_the_stream() {
        let input: Vec<u8> = (0..6 * WINDOW as u32)
            .map(|i| ((i % 32_749).wrapping_mul(0x9E37_79B1) >> 27) as u8)
            .collect();
        for level in [1, 3, 6, 9] {
            let level = Level::new(level).expect("a level");
            for windows_left in 0..3 {
                let mut encoder = Deflater::new(level);
                encoder.base = LAST_BASE - windows_left * WINDOW as u32;
                let mut out = Vec::new();
                encoder.write(&input, &mut out);
                encoder.finish(&mut out);
                assert!(encoder.base < LAST_BASE / 2, "the positions started again");
                assert_eq!(out, compress(&input, level));
            }
        }
    }
}
