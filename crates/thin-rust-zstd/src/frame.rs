// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use crate::{
    BLOCK, Error,
    ErrorKind::{self, Block, Header, Truncated},
    Fallible,
};
pub(crate) const MAGIC: u32 = 0xfd2f_b528;
/// Byte ceilings. A frame cannot borrow window capacity from another frame.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct DecodeLimits {
    /// Largest permitted frame window.
    pub window: u64,
    /// Maximum decoded bytes across all frames.
    pub output: u64,
}
impl DecodeLimits {
    /// Select the HTTP window ceiling from RFC 9659.
    #[must_use]
    pub const fn http(output: u64) -> Self {
        Self {
            window: 1 << 23,
            output,
        }
    }
}
/// The declarations of a frame. Skippable frames have a zero window.
#[derive(Debug, Copy, Clone, Default, PartialEq, Eq)]
pub struct FrameHeader {
    /// Bytes occupied by the header including the magic number.
    pub length: usize,
    /// Required history in bytes.
    pub window: u64,
    /// Length if declared, including zero for a skippable frame.
    pub content_size: Option<u64>,
    /// Required dictionary identifier, zero if unspecified.
    pub dictionary_id: u32,
    /// Whether a checksum follows the last block.
    pub checksum: bool,
    /// Payload bytes to skip for a skippable frame.
    pub skip: Option<u32>,
}
pub(crate) fn word(data: &[u8]) -> u32 {
    let mut b = [0; 4];
    let n = data.len().min(4);
    b[..n].copy_from_slice(&data[..n]);
    u32::from_le_bytes(b)
}
fn fields(d: u8) -> (usize, usize, usize) {
    let w = usize::from(d & 32 == 0);
    let id = [0, 1, 2, 4][usize::from(d & 3)];
    let size = [1 - w, 2, 4, 8][usize::from(d >> 6)];
    (w, id, size)
}
pub(crate) fn header_len(bytes: &[u8]) -> Fallible<usize> {
    if bytes.len() < 4 {
        return Ok(4);
    }
    match word(bytes) {
        MAGIC => {
            let Some(&d) = bytes.get(4) else { return Ok(5) };
            if d & 8 != 0 {
                return Err(Header);
            }
            let (w, id, size) = fields(d);
            Ok(5 + w + id + size)
        }
        0x184d_2a50..=0x184d_2a5f => Ok(8),
        _ => Err(Header),
    }
}

impl FrameHeader {
    /// Read only the header.
    ///
    /// # Errors
    /// Refuses bad magic, reserved flags, truncation and excessive declarations.
    pub fn parse(input: &[u8], limits: DecodeLimits) -> Result<Self, Error> {
        let length = header_len(input).map_err(|k| {
            k.at(if input.len() >= 5 && word(input) == MAGIC {
                4
            } else {
                0
            })
        })?;
        let b = input
            .get(..length)
            .ok_or_else(|| Truncated.at(input.len() as u64))?;
        if word(b) != MAGIC {
            return Ok(Self {
                length,
                skip: Some(word(&b[4..])),
                content_size: Some(0),
                ..Self::default()
            });
        }
        let d = b[4];
        let (w, id, size) = fields(d);
        let dictionary_id = word(&b[5 + w..5 + w + id]);
        let mut raw = [0; 8];
        raw[..size].copy_from_slice(&b[length - size..]);
        let declared = u64::from_le_bytes(raw) + if size == 2 { 256 } else { 0 };
        let content_size = (size > 0).then_some(declared);
        let window = if w == 0 {
            declared
        } else {
            let base = 1024u64 << (b[5] >> 3);
            base + (base >> 3) * u64::from(b[5] & 7)
        };
        if window > limits.window {
            return Err(
                ErrorKind::Window(limits.window).at(if w == 0 { length - size } else { 5 } as u64)
            );
        }
        if declared > limits.output {
            return Err(ErrorKind::Output(limits.output).at((length - size) as u64));
        }
        Ok(Self {
            length,
            window,
            content_size,
            dictionary_id,
            checksum: d & 4 != 0,
            skip: None,
        })
    }
    pub(crate) fn max_block(self) -> usize {
        usize::try_from(self.window)
            .unwrap_or(usize::MAX)
            .min(BLOCK)
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct BlockHeader {
    pub last: bool,
    pub kind: u32,
    pub size: usize,
}
impl BlockHeader {
    pub(crate) fn read(bytes: &[u8], max: usize) -> Fallible<Self> {
        let v = word(&bytes[..3]);
        let kind = (v >> 1) & 3;
        let size = (v >> 3) as usize;
        if kind == 3 || (kind == 1 && max == 0) || size > max {
            return Err(Block);
        }
        Ok(Self {
            kind,
            size,
            last: v & 1 == 1,
        })
    }
    pub(crate) fn wire(self) -> usize {
        if self.kind == 1 { 1 } else { self.size }
    }
}

/// A complete frame extent, with its content still unverified.
#[derive(Debug, Copy, Clone)]
pub struct Frame<'a> {
    /// Frame metadata.
    pub header: FrameHeader,
    /// Complete encoded frame, including any trailer.
    pub bytes: &'a [u8],
}
/// Iterate exact frame extents without allocating. Stop at the first error.
#[derive(Debug)]
pub struct Frames<'a> {
    rest: &'a [u8],
    offset: u64,
    limits: DecodeLimits,
    declared: u64,
}
impl<'a> Frames<'a> {
    /// Inspect all frames. The output limit covers the sum of known sizes.
    #[must_use]
    pub const fn new(bytes: &'a [u8], limits: DecodeLimits) -> Self {
        Self {
            rest: bytes,
            offset: 0,
            limits,
            declared: 0,
        }
    }
    fn next_frame(&mut self) -> Result<Frame<'a>, Error> {
        let h = FrameHeader::parse(self.rest, self.limits)
            .map_err(|e| e.kind.at(self.offset + e.offset))?;
        let short = Truncated.at(self.offset + self.rest.len() as u64);
        let mut n = h.length;
        let size = h.content_size.unwrap_or(0);
        if size > self.limits.output - self.declared {
            return Err(ErrorKind::Output(self.limits.output).at(self.offset));
        }
        self.declared += size;
        if let Some(skip) = h.skip {
            n = n.checked_add(skip as usize).ok_or(short)?;
        } else {
            loop {
                let b = BlockHeader::read(self.rest[n..].get(..3).ok_or(short)?, h.max_block())
                    .map_err(|e| e.at(self.offset + n as u64))?;
                n = n
                    .checked_add(3 + b.wire())
                    .filter(|&v| v <= self.rest.len())
                    .ok_or(short)?;
                if b.last {
                    break;
                }
            }
            if h.checksum {
                n = n.checked_add(4).ok_or(short)?;
            }
        }
        let (bytes, rest) = self.rest.split_at_checked(n).ok_or(short)?;
        self.rest = rest;
        self.offset += n as u64;
        Ok(Frame { header: h, bytes })
    }
}
impl<'a> Iterator for Frames<'a> {
    type Item = Result<Frame<'a>, Error>;
    fn next(&mut self) -> Option<Self::Item> {
        if self.rest.is_empty() {
            return None;
        }
        let res = self.next_frame();
        if res.is_err() {
            self.rest = &[];
        }
        Some(res)
    }
}
