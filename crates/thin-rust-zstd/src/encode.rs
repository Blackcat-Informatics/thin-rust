// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

#![expect(
    clippy::cast_possible_truncation,
    reason = "blocks are at most 128 KiB and hash positions fit in 32 bits"
)]
use crate::{
    BLOCK, Backend, Error, ErrorKind, Fallible, PreparedDictionary,
    frame::MAGIC,
    kernel::Prefix,
    pack::{self, Sequence},
    reserve,
};
use alloc::vec::Vec;
use core::fmt;
use thin_rust_xxh64::Xxh64;

/// The lifetime of an encoder's byte guarantee.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Profile {
    /// Repeatable for a given release and settings.
    #[default]
    Optimized,
    /// Frozen encoding across releases for reproducible artifacts.
    StableV1,
}
/// Compression choices. Invalid levels, windows and empty units are refused at construction.
#[derive(Clone, Copy, Debug)]
pub struct EncoderOptions {
    /// Fast negative levels down to −131072, zero for the default, or 1 through 22.
    pub level: i32,
    /// Base two logarithm of the maximum window, 10 through 31.
    pub window_log: u8,
    /// Append a content checksum to every frame.
    pub checksum: bool,
    /// Start an independent frame after this many bytes.
    pub unit_size: Option<usize>,
    /// Cross-version reproducibility policy.
    pub profile: Profile,
    /// Require a specific implementation, or let the host choose.
    pub backend: Option<Backend>,
}
impl Default for EncoderOptions {
    fn default() -> Self {
        Self {
            level: 3,
            window_log: 20,
            checksum: true,
            unit_size: None,
            profile: Profile::Optimized,
            backend: None,
        }
    }
}
impl EncoderOptions {
    fn validate(self) -> Fallible<Prefix> {
        if !(-131_072..=22).contains(&self.level)
            || !(10..=31).contains(&self.window_log)
            || self.unit_size == Some(0)
        {
            return Err(ErrorKind::Parameter);
        }
        self.backend.unwrap_or_else(Backend::selected).prefix()
    }
    fn block(self) -> usize {
        (1usize << self.window_log)
            .min(BLOCK)
            .min(self.unit_size.unwrap_or(BLOCK))
    }
    fn select_tables(self) -> bool {
        self.profile == Profile::Optimized && self.level >= 4
    }
    fn depth(self) -> usize {
        match self.level {
            ..=3 => 1,
            4..=6 => 4,
            7..=12 => 12,
            13..=18 => 32,
            _ => 64,
        }
    }
}
/// Upper bound for one call, including independent frames. Returns None for overflow or invalid settings.
#[must_use]
pub fn compress_bound(len: usize, options: EncoderOptions) -> Option<usize> {
    options.validate().ok()?;
    let unit = options.unit_size.unwrap_or(usize::MAX);
    let frames = len.div_ceil(unit).max(1);
    let blocks = len.div_ceil(options.block()).checked_add(frames)?;
    len.checked_add(frames.checked_mul(22)?)?
        .checked_add(blocks.checked_mul(3)?)
}

#[derive(Debug, Default)]
struct Work {
    heads: Vec<u32>,
    links: Vec<u32>,
    seq: Vec<Sequence>,
    lits: Vec<u8>,
    packed: Vec<u8>,
    other: Vec<u8>,
    cycle: Vec<u8>,
    tree: Vec<u8>,
    history: pack::History,
}
fn capacity<T>(buf: &mut Vec<T>, size: usize) -> Fallible<()> {
    reserve(buf, size.saturating_sub(buf.len()))
}
impl Work {
    fn prepare(&mut self, n: usize, dict: usize, depth: usize) -> Fallible<()> {
        capacity(&mut self.cycle, 1024)?;
        capacity(&mut self.tree, 128)?;
        capacity(&mut self.heads, hash_size(n + dict))?;
        if depth > 1 {
            capacity(&mut self.links, n + dict)?;
        }
        capacity(&mut self.seq, n / 4)?;
        capacity(&mut self.lits, n)?;
        // A sequence costs at most 26 state bits and 18 offset bits
        // per four matched bytes. Further length bits cost at most one
        // per additional byte. Literals cost at most 11 bits each even
        // while trying a tree. Leave room for descriptions and padding.
        let scratch = n * 3 / 2 + 512;
        capacity(&mut self.packed, scratch)?;
        capacity(&mut self.other, scratch)
    }
    fn bytes(&self) -> usize {
        (self.heads.capacity() + self.links.capacity()) * 4
            + self.seq.capacity() * size_of::<Sequence>()
            + self.lits.capacity()
            + self.packed.capacity()
            + self.other.capacity()
            + self.cycle.capacity()
            + self.tree.capacity()
            + self.history.bytes()
    }
}

fn hash_size(n: usize) -> usize {
    n.next_power_of_two().clamp(64, 65536)
}
#[inline]
fn hash(bytes: &[u8], bits: u32) -> usize {
    let mut raw = [0; 4];
    raw.copy_from_slice(&bytes[..4]);
    (u32::from_le_bytes(raw).wrapping_mul(0x9e37_79b1) >> (32 - bits)) as usize
}
struct Search<'a> {
    data: &'a [u8],
    heads: &'a mut [u32],
    links: &'a mut [u32],
    bits: u32,
    prefix: Prefix,
    depth: usize,
}
impl Search<'_> {
    #[inline]
    fn insert(&mut self, i: usize) -> u32 {
        let slot = hash(&self.data[i..], self.bits);
        let prev = core::mem::replace(&mut self.heads[slot], i as u32 + 1);
        if self.depth > 1 {
            self.links[i] = prev;
        }
        prev
    }
    #[inline]
    fn best(&self, i: usize, mut prev: u32) -> (usize, usize) {
        let source = &self.data[i..];
        let (mut n, mut distance) = (3, 0);
        for _ in 0..self.depth {
            if prev == 0 {
                break;
            }
            let j = prev as usize - 1;
            let candidate = &self.data[j..];
            if candidate[n] == source[n] && candidate[..4] == source[..4] {
                let matched = 4 + (self.prefix)(&source[4..], &candidate[4..]);
                if matched > n {
                    n = matched;
                    distance = i - j;
                    if n == source.len() || n >= 256 {
                        break;
                    }
                }
            }
            if self.depth == 1 {
                break;
            }
            prev = self.links[j];
        }
        (n, distance)
    }
}
fn parse(
    work: &mut Work,
    data: &[u8],
    start: usize,
    options: EncoderOptions,
    prefix: Prefix,
    reps: &mut [usize; 3],
) {
    let n = hash_size(data.len());
    work.heads.clear();
    work.heads.resize(n, 0);
    let depth = options.depth();
    let sparse = options.level == 3 && options.profile == Profile::Optimized;
    if depth > 1 {
        work.links.resize(data.len(), 0);
    }
    let mut search = Search {
        data,
        heads: &mut work.heads,
        links: &mut work.links,
        bits: n.ilog2(),
        depth,
        prefix,
    };
    for i in 0..start.min(data.len().saturating_sub(3)) {
        search.insert(i);
    }
    let mut anchor = start;
    let mut i = start;
    let step = options.level.min(-1).unsigned_abs() as usize;
    work.lits.clear();
    work.seq.clear();
    while i + 4 <= data.len() {
        let prev = search.insert(i);
        let (len, distance) = search.best(i, prev);
        if distance == 0 {
            i += step;
            continue;
        }
        // At level three, price a short match against four bits per
        // literal. Charge six bits for the codes and eight more for the
        // work of executing a sequence. A repeat needs at most one
        // extra bit and therefore always pays for four bytes.
        let skip = if sparse && len <= 8 {
            let repeat = (i != anchor && distance == reps[0]) || reps[1..].contains(&distance);
            !repeat && len * 4 <= 14 + (distance + 3).ilog2() as usize
        } else {
            options.profile == Profile::Optimized && options.level < 3 && len == 4 && distance > 255
        };
        if skip {
            i += step;
            continue;
        }
        if depth >= 4 && i + 4 < data.len() && len < 128 {
            let p = search.heads[hash(&data[i + 1..], search.bits)];
            let (next, d) = search.best(i + 1, p);
            if d != 0 && next * 8 + distance.ilog2() as usize > (len + 1) * 8 + d.ilog2() as usize {
                i += 1;
                continue;
            }
        }
        let ll = i - anchor;
        let index = reps.iter().position(|&x| x == distance);
        let offset = match index {
            Some(j) if j != 0 || ll != 0 => {
                reps[..=j].rotate_right(1);
                j + usize::from(ll != 0)
            }
            _ => {
                *reps = [distance, reps[0], reps[1]];
                distance + 3
            }
        };
        work.lits.extend_from_slice(&data[anchor..i]);
        work.seq.push(Sequence::new(ll, len, offset as u32));
        let end = i + len;
        if (depth > 1 || sparse) && end < data.len() {
            for p in (i + 1..end.min(data.len() - 3)).step_by(if len >= 128 {
                8
            } else if sparse && len > 12 {
                3
            } else {
                1
            }) {
                search.insert(p);
            }
        }
        i = end;
        anchor = i;
    }
    work.lits.extend_from_slice(&data[anchor..]);
}

// Sample both bytes and adjacent pairs. A broad alphabet alone cannot
// distinguish random bytes from a repeated binary record.
fn looks_random(data: &[u8]) -> bool {
    if data.len() < 8192 {
        return false;
    }
    let mut seen = [0u64; 4];
    let mut tags = [0u64; 64];
    let mut hits = 0;
    for i in 0..8 {
        let start = i * (data.len() - 128) / 7;
        let part = &data[start..start + 128];
        for &b in part {
            seen[usize::from(b >> 6)] |= 1u64 << (b & 63);
        }
        for pair in part.as_chunks::<2>().0 {
            let tag = usize::from(u16::from_le_bytes(*pair).wrapping_mul(40503) >> 4);
            let mask = 1u64 << (tag & 63);
            hits += usize::from(tags[tag >> 6] & mask != 0);
            tags[tag >> 6] |= mask;
        }
    }
    hits < 56 && seen.iter().map(|x| x.count_ones()).sum::<u32>() >= 240
}
fn emit(out: &mut Vec<u8>, payload: &[u8], size: usize, kind: u32, last: bool) {
    let tag = ((size as u32) << 3) | (kind << 1) | u32::from(last);
    out.extend_from_slice(&tag.to_le_bytes()[..3]);
    out.extend_from_slice(payload);
}

/// A reusable streaming compressor. The caller retains ownership of all emitted bytes.
#[derive(Debug)]
pub struct Encoder<'a> {
    options: EncoderOptions,
    prefix: Prefix,
    dict: Option<&'a PreparedDictionary<'a>>,
    work: Work,
    input: Vec<u8>,
    start: usize,
    frame: u64,
    reps: [usize; 3],
    hash: Xxh64,
    finished: bool,
    ended_unit: bool,
    failed: bool,
}
impl<'a> Encoder<'a> {
    /// Validate options. Storage grows on demand.
    ///
    /// # Errors
    /// Refuses invalid settings and unavailable backends.
    pub fn new(mut options: EncoderOptions) -> Result<Self, Error> {
        let prefix = options.validate().map_err(|e| e.at(0))?;
        if options.level == 0 {
            options.level = 3;
        }
        Ok(Self {
            options,
            prefix,
            dict: None,
            work: Work::default(),
            input: Vec::new(),
            start: 0,
            frame: 0,
            reps: [1, 4, 8],
            hash: Xxh64::new(),
            finished: false,
            ended_unit: false,
            failed: false,
        })
    }
    /// Set initial history before writing.
    ///
    /// # Errors
    /// Refuses an active or finished stream.
    pub fn set_dictionary(&mut self, dict: &'a PreparedDictionary<'a>) -> Result<(), Error> {
        if !self.input.is_empty() || self.frame != 0 || self.finished || self.ended_unit {
            return Err(ErrorKind::State.at(self.frame));
        }
        self.dict = Some(dict);
        Ok(())
    }
    fn dictionary(&self) -> &'a [u8] {
        let src = self.dict.map_or(&[][..], |d| d.history);
        &src[src.len().saturating_sub(BLOCK)..]
    }
    /// Reserve all block work buffers.
    ///
    /// # Errors
    /// A refused allocation leaves the stream usable.
    pub fn prepare(&mut self) -> Result<(), Error> {
        let n = self.options.block();
        let dict = self.dictionary().len();
        if self.options.select_tables() {
            self.work.history.prepare().map_err(|k| k.at(self.frame))?;
        }
        capacity(&mut self.input, n + dict)
            .and_then(|()| self.work.prepare(n, dict, self.options.depth()))
            .map_err(|k| k.at(self.frame))
    }
    /// Total bytes reserved in internal vectors.
    #[must_use]
    pub fn workspace_bytes(&self) -> usize {
        self.work.bytes() + self.input.capacity()
    }
    /// Discard the current stream and retain prepared storage and dictionary.
    pub fn reset(&mut self) {
        self.input.clear();
        self.frame = 0;
        self.start = 0;
        self.finished = false;
        self.ended_unit = false;
        self.failed = false;
        self.hash = Xxh64::new();
    }
    fn header(&mut self, out: &mut Vec<u8>, last: bool, n: usize) {
        let id = self.dict.map_or(0, PreparedDictionary::id);
        self.reps = self
            .dict
            .map_or([1, 4, 8], |d| d.tables.reps.map(|x| x as usize));
        let flag = if !last {
            0
        } else if n < 256 {
            32
        } else if n < 65792 {
            96
        } else {
            160
        };
        out.extend_from_slice(&MAGIC.to_le_bytes());
        out.push(flag | (u8::from(self.options.checksum) * 4) | if id != 0 { 3 } else { 0 });
        if !last {
            out.push((self.options.window_log - 10) << 3);
        }
        if id != 0 {
            out.extend_from_slice(&id.to_le_bytes());
        }
        match flag {
            32 => out.push(n as u8),
            96 => out.extend_from_slice(&((n - 256) as u16).to_le_bytes()),
            160 => out.extend_from_slice(&(n as u32).to_le_bytes()),
            _ => {}
        }
    }

    fn block(&mut self, out: &mut Vec<u8>, last: bool) -> Fallible<()> {
        let mut input = core::mem::take(&mut self.input);
        let result = self.encode_block(&input, out, last);
        input.clear();
        self.input = input;
        self.start = 0;
        result
    }
    // Test one short period before constructing a hash index. A following
    // block may continue the same period at a different phase.
    fn periodic(&mut self, raw: &[u8], out: &mut Vec<u8>, last: bool) -> Fallible<bool> {
        let w = &mut self.work;
        let n = raw.len();
        if self.frame == 0 {
            w.cycle.clear();
        }
        if n < 4096 || self.options.profile != Profile::Optimized {
            w.cycle.clear();
            return Ok(false);
        }
        let prev = w.cycle.len();
        let (period, lit) = if prev != 0 && raw.starts_with(&w.cycle) {
            (prev, 0)
        } else {
            w.cycle.clear();
            let Some(d) = (1..=1024).find(|&i| raw[i..i + 8] == raw[..8]) else {
                return Ok(false);
            };
            (d, d)
        };
        if (self.prefix)(&raw[period..], raw) != n - period {
            w.cycle.clear();
            return Ok(false);
        }
        w.packed.clear();
        capacity(&mut w.packed, lit + 32)?;
        // Raw literals retain the period even if their alphabet is broad.
        let tag = if lit < 32 { lit << 3 } else { (lit << 4) | 4 };
        w.packed
            .extend_from_slice(&tag.to_le_bytes()[..if lit < 32 { 1 } else { 2 }]);
        w.packed.extend_from_slice(&raw[..lit]);
        let seq = [Sequence::new(lit, n - lit, period as u32 + 3)];
        if self.options.select_tables() {
            w.history
                .write(&mut w.packed, &seq, &mut w.other, self.options.level, n);
        } else {
            pack::sequences(&mut w.packed, &seq, &mut w.other, false);
        }
        if !last {
            w.cycle.clear();
            capacity(&mut w.cycle, period)?;
            w.cycle.extend_from_slice(&raw[n - period..]);
        }
        self.reps = [period, self.reps[0], self.reps[1]];
        emit(out, &w.packed, w.packed.len(), 2, last);
        Ok(true)
    }
    fn encode_block(&mut self, input: &[u8], out: &mut Vec<u8>, last: bool) -> Fallible<()> {
        let raw = &input[self.start..];
        let n = raw.len();
        if out.capacity() - out.len() < n + 21 {
            reserve(out, n + 21)?;
        }
        if self.frame == 0 {
            self.work.tree.clear();
            if self.options.select_tables() {
                self.work.history.start(self.dict)?;
            }
            self.header(out, last, n);
        }
        if self.options.checksum {
            self.hash.update(raw);
        }
        if n > 1 && raw.iter().all(|&b| b == raw[0]) {
            self.work.cycle.clear();
            emit(out, &raw[..1], n, 1, last);
        } else if self.periodic(raw, out, last)? {
            // Already emitted as a single sequence.
        } else if n < 8
            || (self.options.profile == Profile::Optimized
                && self.options.level <= 3
                && self.start == 0
                && looks_random(raw))
        {
            emit(out, raw, n, 0, last);
        } else {
            self.work.prepare(n, self.start, self.options.depth())?;
            let mut reps = self.reps;
            parse(
                &mut self.work,
                input,
                self.start,
                self.options,
                self.prefix,
                &mut reps,
            );
            let w = &mut self.work;
            w.packed.clear();
            let tree = pack::literals(&w.lits, &mut w.packed, &mut w.other, &w.tree);
            if self.options.select_tables() {
                w.history
                    .write(&mut w.packed, &w.seq, &mut w.other, self.options.level, n);
            } else {
                pack::sequences(
                    &mut w.packed,
                    &w.seq,
                    &mut w.other,
                    self.options.profile == Profile::Optimized,
                );
            }
            if w.packed.len() < n {
                emit(out, &w.packed, w.packed.len(), 2, last);
                if !tree.is_empty() {
                    w.tree.clear();
                    w.tree.extend_from_slice(&w.packed[tree]);
                }
                self.reps = reps;
            } else {
                emit(out, raw, n, 0, last);
            }
        }
        self.frame += n as u64;
        if last {
            if self.options.checksum {
                out.extend_from_slice(&self.hash.finish().to_le_bytes()[..4]);
            }
            self.hash = Xxh64::new();
            self.frame = 0;
            self.ended_unit = true;
        }
        Ok(())
    }
    /// Append encoded blocks. On allocation failure discard provisional output and reset.
    ///
    /// # Errors
    /// Refuses a finished stream or allocation failure.
    pub fn write(&mut self, mut data: &[u8], out: &mut Vec<u8>) -> Result<(), Error> {
        if self.finished || self.failed {
            return Err(ErrorKind::State.at(self.frame));
        }
        while !data.is_empty() {
            self.step(&mut data, out)?;
        }
        Ok(())
    }
    // Buffer a prefix of nonempty `data` and append at most one encoded block.
    fn step(&mut self, data: &mut &[u8], out: &mut Vec<u8>) -> Result<(), Error> {
        let unit = self.options.unit_size.map_or(u64::MAX, |n| n as u64);
        self.ended_unit = false;
        if self.frame == 0 && self.input.is_empty() {
            let dictionary = self.dictionary();
            reserve(&mut self.input, dictionary.len()).map_err(|e| e.at(0))?;
            self.input.extend_from_slice(dictionary);
            self.start = dictionary.len();
        }
        let block = self
            .options
            .block()
            .min(usize::try_from(unit - self.frame).unwrap_or(usize::MAX));
        let count = data.len().min(block - (self.input.len() - self.start));
        if count > self.input.capacity() - self.input.len() {
            let extra = count.max(self.input.len().min(block + self.start - self.input.len()));
            reserve(&mut self.input, extra).map_err(|e| e.at(self.frame))?;
        }
        self.input.extend_from_slice(&data[..count]);
        *data = &data[count..];
        if self.input.len() - self.start == block {
            let last = unit - self.frame == block as u64;
            if last || !data.is_empty() {
                self.block(out, last).map_err(|e| e.at(self.frame))?;
            }
        }
        Ok(())
    }
    /// Finish a nonempty pending frame without ending the stream.
    /// Further writes begin an independent frame.
    ///
    /// # Errors
    /// Refuses a finished stream or a storage failure.
    pub fn flush_frame(&mut self, out: &mut Vec<u8>) -> Result<(), Error> {
        if self.finished || self.failed {
            return Err(ErrorKind::State.at(self.frame));
        }
        if !self.input.is_empty() || self.frame != 0 {
            self.block(out, true).map_err(|e| e.at(self.frame))?;
        }
        Ok(())
    }
    /// End the stream, including its last block and checksum.
    ///
    /// # Errors
    /// Refuses a second finish or storage failure.
    pub fn finish(&mut self, out: &mut Vec<u8>) -> Result<(), Error> {
        if self.finished || self.failed {
            return Err(ErrorKind::State.at(0));
        }
        if !self.ended_unit {
            self.block(out, true).map_err(|e| e.at(self.frame))?;
        }
        self.finished = true;
        Ok(())
    }
    /// Encode `data` and pass each finished block to `sink` through `staging`.
    /// The pieces concatenate to what [`Self::write`] appends for the same
    /// input and boundaries.
    ///
    /// Each call to `sink` receives one block, with the frame header before the
    /// first block of a frame and the checksum after its last. A piece fits in
    /// [`compress_bound`] of one block, the smallest of 128 KiB, the window and
    /// the unit size. Reserve that much to keep `staging` from growing. Its
    /// earlier contents are discarded and it is empty on return.
    ///
    /// Pieces are provisional until [`Self::finish_to`] succeeds.
    ///
    /// # Errors
    /// Returns [`SinkError::Codec`] for an encoder refusal and
    /// [`SinkError::Sink`] for the first error of `sink`, after which `sink` is
    /// not called again. After either error every write, flush and finish
    /// refuses with [`ErrorKind::State`] until [`Self::reset`].
    pub fn write_to<E>(
        &mut self,
        mut data: &[u8],
        staging: &mut Vec<u8>,
        mut sink: impl FnMut(&[u8]) -> Result<(), E>,
    ) -> Result<(), SinkError<E>> {
        staging.clear();
        if self.finished || self.failed {
            return Err(SinkError::Codec(ErrorKind::State.at(self.frame)));
        }
        while !data.is_empty() {
            self.deliver(staging, &mut sink, |me, out| me.step(&mut data, out))?;
        }
        Ok(())
    }

    /// Finish a pending frame and deliver its output, as [`Self::flush_frame`].
    ///
    /// # Errors
    /// Reports the same failures as [`Self::write_to`].
    pub fn flush_frame_to<E>(
        &mut self,
        staging: &mut Vec<u8>,
        mut sink: impl FnMut(&[u8]) -> Result<(), E>,
    ) -> Result<(), SinkError<E>> {
        self.deliver(staging, &mut sink, Self::flush_frame)
    }

    /// End the stream and deliver its last block and checksum, as [`Self::finish`].
    ///
    /// # Errors
    /// Reports the same failures as [`Self::write_to`].
    pub fn finish_to<E>(
        &mut self,
        staging: &mut Vec<u8>,
        mut sink: impl FnMut(&[u8]) -> Result<(), E>,
    ) -> Result<(), SinkError<E>> {
        self.deliver(staging, &mut sink, Self::finish)
    }

    fn deliver<E>(
        &mut self,
        staging: &mut Vec<u8>,
        sink: &mut impl FnMut(&[u8]) -> Result<(), E>,
        step: impl FnOnce(&mut Self, &mut Vec<u8>) -> Result<(), Error>,
    ) -> Result<(), SinkError<E>> {
        staging.clear();
        let produced = step(self, staging).map_err(SinkError::Codec);
        // Set before the call so that an unwinding sink also stops the stream.
        self.failed = true;
        let delivered = match produced {
            Ok(()) if staging.is_empty() => Ok(()),
            Ok(()) => sink(staging).map_err(SinkError::Sink),
            Err(error) => Err(error),
        };
        staging.clear();
        self.failed = delivered.is_err();
        delivered
    }

    fn slices(&mut self, data: &[u8], out: &mut Vec<u8>) -> Result<(), Error> {
        let unit = self.options.unit_size.unwrap_or(data.len());
        for frame in data.chunks(unit) {
            let mut blocks = frame.chunks(self.options.block());
            while let Some(block) = blocks.next() {
                self.encode_block(block, out, blocks.len() == 0)
                    .map_err(|e| e.at(self.frame))?;
            }
        }
        self.finished = true;
        Ok(())
    }
    /// Start afresh and append a complete stream. Rolls back output on failure.
    ///
    /// # Errors
    /// Reports storage failure.
    pub fn compress_into(&mut self, data: &[u8], out: &mut Vec<u8>) -> Result<(), Error> {
        self.reset();
        let start = out.len();
        let r = if self.dict.is_some() || data.is_empty() {
            self.write(data, out).and_then(|()| self.finish(out))
        } else {
            self.slices(data, out)
        };
        if r.is_err() {
            out.truncate(start);
            self.reset();
        }
        r
    }
}
/// A delivery failure: the encoder's own error, or the sink's error unchanged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SinkError<E> {
    /// The encoder refused the input or ran out of storage.
    Codec(Error),
    /// The sink returned an error. The encoder refuses use until reset.
    Sink(E),
}
impl<E> fmt::Display for SinkError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Codec(_) => "the encoder refused the stream",
            Self::Sink(_) => "the sink refused an encoded block",
        })
    }
}
impl<E: core::error::Error + 'static> core::error::Error for SinkError<E> {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::Codec(error) => Some(error),
            Self::Sink(error) => Some(error),
        }
    }
}

/// Compress a slice. Refuses invalid settings, unavailable backends and storage failure.
///
/// # Errors
/// Refuses invalid settings, unavailable backends and storage failure.
pub fn compress(data: &[u8], options: EncoderOptions) -> Result<Vec<u8>, Error> {
    let mut out = Vec::new();
    compress_into(data, &mut out, options)?;
    Ok(out)
}
/// Append compressed bytes, preserving the original prefix on any refusal.
///
/// # Errors
/// Reports the same failures as compress.
pub fn compress_into(data: &[u8], out: &mut Vec<u8>, options: EncoderOptions) -> Result<(), Error> {
    Encoder::new(options)?.compress_into(data, out)
}
