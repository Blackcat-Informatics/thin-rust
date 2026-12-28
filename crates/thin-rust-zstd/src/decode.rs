// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use crate::{
    DecodeLimits, Error,
    ErrorKind::{self, Size, Truncated},
    Fallible, FrameHeader, PreparedDictionary,
    block::History,
    entropy::Tables,
    frame::{BlockHeader, header_len, word},
    reserve,
};
use alloc::vec::Vec;
use thin_rust_xxh64::Xxh64;

/// Why the decoder paused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// Supply more encoded data or finish at EOF.
    Input,
    /// Drain pending bytes before supplying more data.
    Output,
    /// A complete frame was verified or skipped.
    Frame,
}
/// Discard exactly the consumed input prefix and take the written output prefix.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    /// Bytes of input consumed.
    pub consumed: usize,
    /// Bytes placed in the output.
    pub written: usize,
    /// Reason for stopping.
    pub status: Status,
}
#[derive(Debug, Clone, Copy)]
enum Phase {
    Header(usize),
    Skip(usize),
    Block,
    Body(BlockHeader),
    Checksum,
    End,
}

/// A push decoder. All output is provisional until the complete stream passes validation.
#[derive(Debug)]
pub struct Decoder<'a> {
    limits: DecodeLimits,
    dict: Option<&'a PreparedDictionary<'a>>,
    tables: Tables,
    phase: Phase,
    header: FrameHeader,
    partial: Vec<u8>,
    history: Vec<u8>,
    literals: Vec<u8>,
    read: usize,
    input: u64,
    output: u64,
    size: u64,
    hash: Xxh64,
    error: Option<Error>,
    complete: bool,
    direct: bool,
}
impl<'a> Decoder<'a> {
    /// Start without allocating. History grows only as blocks arrive.
    #[must_use]
    pub const fn new(limits: DecodeLimits) -> Self {
        Self {
            limits,
            dict: None,
            tables: Tables::new(),
            phase: Phase::Header(4),
            header: FrameHeader {
                length: 0,
                window: 0,
                content_size: None,
                dictionary_id: 0,
                checksum: false,
                skip: None,
            },
            partial: Vec::new(),
            history: Vec::new(),
            literals: Vec::new(),
            read: 0,
            input: 0,
            output: 0,
            size: 0,
            hash: Xxh64::new(),
            error: None,
            complete: false,
            direct: false,
        }
    }
    /// Use a prepared dictionary for every data frame. Call before feeding input.
    ///
    /// # Errors
    /// Refuses a change after input has been consumed.
    pub fn set_dictionary(&mut self, dict: &'a PreparedDictionary<'a>) -> Result<(), Error> {
        if self.input != 0 {
            return Err(ErrorKind::State.at(self.input));
        }
        self.dict = Some(dict);
        Ok(())
    }
    /// Start another stream with the same limits, dictionary and storage.
    pub fn reset(&mut self) {
        self.phase = Phase::Header(4);
        self.partial.clear();
        self.history.clear();
        self.read = 0;
        self.input = 0;
        self.output = 0;
        self.complete = false;
        self.error = None;
    }
    /// Bytes reserved for variable-size work buffers. Excludes the borrowed dictionary.
    #[must_use]
    pub fn workspace_bytes(&self) -> usize {
        self.partial.capacity() + self.history.capacity() + self.literals.capacity()
    }
    /// Reserve scratch for a window.
    ///
    /// # Errors
    /// Refuses oversized requests, capacity overflow and allocation failure.
    pub fn prepare(&mut self, window: usize) -> Result<(), Error> {
        if window as u64 > self.limits.window {
            return Err(ErrorKind::Window(self.limits.window).at(self.input));
        }
        let block = window.min(crate::BLOCK);
        let history = window
            .checked_add(2 * block)
            .ok_or_else(|| ErrorKind::Storage.at(self.input))?;
        for (buf, n) in [
            (&mut self.partial, block.max(18)),
            (&mut self.history, history),
            (&mut self.literals, block),
        ] {
            reserve(buf, n.saturating_sub(buf.len())).map_err(|e| e.at(self.input))?;
        }
        Ok(())
    }
    fn begin(&mut self, b: &[u8]) -> Result<(), Error> {
        let at = self.input - b.len() as u64;
        let n = header_len(b).map_err(|e| e.at(at + if b.len() > 4 { 4 } else { 0 }))?;
        if n > b.len() {
            self.phase = Phase::Header(n);
            return Ok(());
        }
        let h = FrameHeader::parse(b, self.limits).map_err(|e| e.kind.at(at + e.offset))?;
        if let Some(skip) = h.skip {
            self.phase = Phase::Skip(skip as usize);
            return Ok(());
        }
        if h.content_size.unwrap_or(0) > self.limits.output - self.output {
            return Err(ErrorKind::Output(self.limits.output).at(at));
        }
        if h.dictionary_id != 0 && self.dict.map(PreparedDictionary::id) != Some(h.dictionary_id) {
            return Err(ErrorKind::Dictionary.at(at));
        }
        self.tables = self.dict.map_or_else(Tables::new, |d| d.tables.clone());
        self.header = h;
        self.size = 0;
        self.hash = Xxh64::new();
        if !self.direct {
            self.history.clear();
        }
        self.read = self.history.len();
        self.phase = Phase::Block;
        Ok(())
    }
    fn body(&mut self, block: BlockHeader, b: &[u8]) -> Fallible<()> {
        let window = self.header.window;
        let max = self.header.max_block();
        let keep = usize::try_from(window).unwrap_or(usize::MAX);
        if !self.direct
            && self.history.len().saturating_sub(keep) >= max
            && self.history.len() > keep
        {
            let remove = self.history.len() - keep;
            self.history.copy_within(remove.., 0);
            self.history.truncate(keep);
        }
        self.read = self.history.len();
        let budget = self.limits.output - self.output;
        let declared = self
            .header
            .content_size
            .map_or(u64::MAX, |total| total - self.size);
        let allowed = usize::try_from(declared.min(budget)).unwrap_or(usize::MAX);
        let refusal = if declared <= budget {
            Size
        } else {
            ErrorKind::Output(self.limits.output)
        };
        let mut dest = History {
            bytes: &mut self.history,
            dictionary: self.dict.map_or(&[], |d| d.history),
            window,
            frame_size: self.size,
            start: self.read,
            max,
            allowed,
            refusal,
        };
        match block.kind {
            0 => {
                dest.room(block.size)?;
                dest.bytes.extend_from_slice(b);
            }
            1 => {
                dest.room(block.size)?;
                dest.bytes.resize(self.read + block.size, b[0]);
            }
            _ => dest.compressed(b, &mut self.tables, &mut self.literals)?,
        }
        let added = &self.history[self.read..];
        self.size += added.len() as u64;
        self.output += added.len() as u64;
        if self.header.checksum {
            self.hash.update(added);
        }
        if block.last && self.header.content_size.is_some_and(|v| v != self.size) {
            return Err(Size);
        }
        self.phase = if !block.last {
            Phase::Block
        } else if self.header.checksum {
            Phase::Checksum
        } else {
            Phase::End
        };
        Ok(())
    }
    fn process(&mut self, b: &[u8]) -> Result<(), Error> {
        let at = self.input - b.len() as u64;
        match self.phase {
            Phase::Header(_) => return self.begin(b),
            Phase::Block => {
                self.phase = Phase::Body(
                    BlockHeader::read(b, self.header.max_block()).map_err(|k| k.at(at))?,
                );
            }
            Phase::Body(block) => self.body(block, b).map_err(|k| k.at(at))?,
            Phase::Checksum => {
                if self.hash.finish() & 0xffff_ffff != u64::from(word(b)) {
                    return Err(ErrorKind::Checksum.at(at));
                }
                self.phase = Phase::End;
            }
            _ => return Err(ErrorKind::State.at(at)),
        }
        Ok(())
    }
    /// Decode into caller storage. Refuses invalid data and exhausted resources.
    /// A refusal persists until reset. At a frame boundary, resubmit any unread suffix.
    ///
    /// # Errors
    /// Reports malformed input, exceeded limits and allocation failure.
    pub fn feed(&mut self, src: &[u8], out: &mut [u8]) -> Result<Progress, Error> {
        if let Some(e) = self.error {
            return Err(e);
        }
        let res = self.run(src, out);
        self.error = res.as_ref().err().copied();
        res
    }
    fn run(&mut self, src: &[u8], out: &mut [u8]) -> Result<Progress, Error> {
        let mut consumed = 0;
        let mut written = 0;
        let status = loop {
            if self.direct {
                self.read = self.history.len();
            }
            let n = (self.history.len() - self.read).min(out.len() - written);
            out[written..written + n].copy_from_slice(&self.history[self.read..self.read + n]);
            written += n;
            self.read += n;
            if self.read < self.history.len() {
                break Status::Output;
            }
            let need = match self.phase {
                Phase::End => {
                    self.complete = true;
                    self.phase = Phase::Header(4);
                    break Status::Frame;
                }
                Phase::Skip(remaining) => {
                    let count = remaining.min(src.len() - consumed);
                    self.input += count as u64;
                    consumed += count;
                    if count == remaining {
                        self.phase = Phase::End;
                        continue;
                    }
                    self.phase = Phase::Skip(remaining - count);
                    break Status::Input;
                }
                Phase::Header(n) => n,
                Phase::Block => 3,
                Phase::Body(h) => h.wire(),
                Phase::Checksum => 4,
            };
            let missing = need - self.partial.len();
            let n = missing.min(src.len() - consumed);
            if n > 0 {
                self.complete = false;
            }
            let chunk = &src[consumed..consumed + n];
            consumed += n;
            self.input += n as u64;
            if n == need && !matches!(self.phase, Phase::Header(_)) {
                self.process(chunk)?;
            } else {
                reserve(&mut self.partial, missing).map_err(|k| k.at(self.input))?;
                self.partial.extend_from_slice(chunk);
                if self.partial.len() < need {
                    break Status::Input;
                }
                let mut buf = core::mem::take(&mut self.partial);
                self.process(&buf)?;
                if !matches!(self.phase,Phase::Header(n) if n>buf.len()) {
                    buf.clear();
                }
                self.partial = buf;
            }
        };
        Ok(Progress {
            consumed,
            written,
            status,
        })
    }
    /// Verify that at least one frame finished, without a partial frame or pending output.
    ///
    /// # Errors
    /// Reports any prior failure or an incomplete stream.
    pub fn finish(&self) -> Result<(), Error> {
        if let Some(e) = self.error {
            return Err(e);
        }
        if self.complete {
            Ok(())
        } else {
            Err(Truncated.at(self.input))
        }
    }
    /// Append a complete stream. Reset the decoder first and undo the append on error.
    ///
    /// # Errors
    /// Reports the same errors as feed and finish.
    pub fn decompress_into(&mut self, mut data: &[u8], out: &mut Vec<u8>) -> Result<(), Error> {
        self.reset();
        let start = out.len();
        // The caller already retains every decoded byte. Borrow that storage
        // for history and checkpoint the length for late checksum failures.
        self.direct = true;
        core::mem::swap(&mut self.history, out);
        let result = (|| {
            loop {
                let p = self.feed(data, &mut [])?;
                data = &data[p.consumed..];
                if data.is_empty() {
                    return self.finish();
                }
            }
        })();
        core::mem::swap(&mut self.history, out);
        self.direct = false;
        self.read = 0;
        if result.is_err() {
            out.truncate(start);
        }
        result
    }
}
/// Decode complete frames. Use the result itself as history.
///
/// # Errors
/// Reports malformed data, truncation, allocation failure or exceeded limits.
pub fn decompress(data: &[u8], limits: DecodeLimits) -> Result<Vec<u8>, Error> {
    let mut out = Vec::new();
    Decoder::new(limits).decompress_into(data, &mut out)?;
    Ok(out)
}
/// Append checked output. On any refusal the original vector length and bytes are preserved.
///
/// # Errors
/// Reports the same failures as decompress.
pub fn decompress_into(data: &[u8], out: &mut Vec<u8>, limits: DecodeLimits) -> Result<(), Error> {
    Decoder::new(limits).decompress_into(data, out)
}
