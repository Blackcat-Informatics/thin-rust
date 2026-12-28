// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use crate::{
    ErrorKind::{self, Block, Entropy, Sequence},
    Fallible,
    entropy::{self, Code, Fse, Huffman, LOG, MAX, PREDEFINED, Reverse, Tables, byte, take},
    frame::word,
    reserve,
};
use alloc::vec::Vec;

fn literals(
    src: &mut &[u8],
    tables: &mut Tables,
    buf: &mut Vec<u8>,
    dest: &History<'_>,
) -> Fallible<()> {
    let tag = *src.first().ok_or(Entropy)?;
    let kind = tag & 3;
    let format = usize::from((tag >> 2) & 3);
    let width = if kind < 2 {
        [1, 2, 1, 3][format]
    } else {
        [3, 3, 4, 5][format]
    };
    let mut bytes = [0; 8];
    bytes[..width].copy_from_slice(take(src, width)?);
    let h = u64::from_le_bytes(bytes);
    let bits = [10, 10, 14, 18][format];
    let n = if kind < 2 {
        h >> if width == 1 { 3 } else { 4 }
    } else {
        (h >> 4) & ((1 << bits) - 1)
    };
    let len = usize::try_from(n).map_err(|_cause| Block)?;
    if len > dest.allowed {
        return Err(dest.refusal);
    }
    if len > dest.max {
        return Err(Block);
    }
    buf.clear();
    reserve(buf, len)?;
    match kind {
        0 => buf.extend_from_slice(take(src, len)?),
        1 => buf.resize(len, byte(src)?),
        _ => {
            let size = usize::try_from(h >> (4 + bits)).map_err(|_cause| Entropy)?;
            let mut encoded = take(src, size)?;
            if kind == 2 {
                tables.huff = Some(Huffman::parse(&mut encoded)?);
            }
            let tree = tables.huff.as_ref().ok_or(Entropy)?;
            buf.resize(len, 0);
            if format == 0 {
                tree.unpack(encoded, buf)?;
            } else {
                tree.unpack_four(encoded, buf)?;
            }
        }
    }
    Ok(())
}

fn setup(src: &mut &[u8], tables: &mut Tables) -> Fallible<usize> {
    let first = usize::from(byte(src)?);
    let count = match first {
        0 => return Ok(0),
        1..=127 => first,
        128..=254 => (first - 128) * 256 + usize::from(byte(src)?),
        _ => 0x7f00 + word(take(src, 2)?) as usize,
    };
    let modes = byte(src)?;
    if modes & 3 != 0 || count == 0 {
        return Err(Entropy);
    }
    let repeat = tables.seq.is_some();
    let states = tables.seq.get_or_insert_with(|| PREDEFINED.clone());
    for i in 0..3 {
        match (modes >> (6 - i * 2)) & 3 {
            0 if repeat => states[i] = PREDEFINED[i].clone(),
            0 => {}
            1 => {
                let sym = byte(src)?;
                if sym > MAX[i] {
                    return Err(Entropy);
                }
                states[i] = Fse::from_symbols(&Fse::single(sym), i);
            }
            2 => states[i] = Fse::from_symbols(&Fse::parse(src, MAX[i], LOG[i])?, i),
            _ if !repeat => return Err(Entropy),
            _ => {}
        }
    }
    Ok(count)
}

struct Sequences<'a> {
    bits: Reverse<'a>,
    state: [usize; 3],
}
impl<'a> Sequences<'a> {
    fn start(src: &'a [u8], f: &[Fse<Code>; 3]) -> Fallible<Self> {
        let mut bits = Reverse::new(src)?;
        let mut state = [0; 3];
        for i in 0..3 {
            state[i] = bits.read(f[i].log)? as usize;
        }
        Ok(Self { bits, state })
    }
    #[inline]
    fn read(&mut self, tables: &[Fse<Code>; 3], last: bool) -> Fallible<(usize, usize, u32)> {
        let [l, o, m] = core::array::from_fn(|i| tables[i].rows[self.state[i]]);
        // End positions in wire order. The last sequence omits the
        // transitions. Up to seven high bits are lost to alignment.
        let offset_end = o.extra;
        let match_end = offset_end + m.extra;
        let literal_end = match_end + l.extra;
        let ll_end = literal_end + l.bits;
        let ml_end = ll_end + m.bits;
        let width = ml_end + o.bits;
        let [distance, matched, literal] = if width <= 57 && !last {
            let word = self.bits.window();
            self.bits.left = self
                .bits
                .left
                .checked_sub(usize::from(width))
                .ok_or(Entropy)?;
            // A leading field of width zero shifts by 64 and has offset_end zero mask.
            #[expect(
                clippy::cast_possible_truncation,
                reason = "the mask selects at most 31 low bits"
            )]
            let get =
                |end: u8, n: u8| word.wrapping_shr(u32::from(64 - end)) as u32 & ((1u32 << n) - 1);
            self.state = [
                l.base as usize + get(ll_end, l.bits) as usize,
                o.base as usize + get(width, o.bits) as usize,
                m.base as usize + get(ml_end, m.bits) as usize,
            ];
            [
                get(offset_end, o.extra),
                get(match_end, m.extra),
                get(literal_end, l.extra),
            ]
        } else {
            let extras = self.bits.three(offset_end, m.extra, l.extra)?;
            if !last {
                let [ll, ml, of] = self.bits.three(l.bits, m.bits, o.bits)?;
                self.state = [
                    l.base as usize + ll as usize,
                    o.base as usize + of as usize,
                    m.base as usize + ml as usize,
                ];
            }
            extras
        };
        let raw = o.value + distance;
        let length = m.value + matched;
        let literals = l.value + literal;
        Ok((literals as usize, length as usize, raw))
    }
}

pub(crate) struct History<'a> {
    pub bytes: &'a mut Vec<u8>,
    pub dictionary: &'a [u8],
    pub window: u64,
    pub frame_size: u64,
    pub start: usize,
    pub max: usize,
    pub allowed: usize,
    pub refusal: ErrorKind,
}
impl History<'_> {
    pub(crate) fn room(&mut self, n: usize) -> Fallible<()> {
        let size = self.bytes.len() - self.start + n;
        if size > self.max {
            return Err(Block);
        }
        if size > self.allowed {
            return Err(self.refusal);
        }
        if self.bytes.capacity() - self.bytes.len() < n {
            let grow = n.max(
                self.bytes
                    .len()
                    .min(self.max - size)
                    .min(self.allowed - size),
            );
            reserve(self.bytes, grow)?;
        }
        Ok(())
    }
    #[inline(never)]
    fn copy(&mut self, distance: usize, mut n: usize) -> Fallible<()> {
        let produced = self.frame_size + (self.bytes.len() - self.start) as u64;
        if distance as u64 > produced {
            if produced > self.window {
                return Err(Sequence);
            }
            let behind = distance - usize::try_from(produced).map_err(|_cause| Sequence)?;
            let from = self.dictionary.len().checked_sub(behind).ok_or(Sequence)?;
            let count = n.min(behind);
            self.bytes
                .extend_from_slice(&self.dictionary[from..from + count]);
            n -= count;
        } else if distance as u64 > self.window {
            return Err(Sequence);
        }
        if n == 0 {
            return Ok(());
        }
        let from = self.bytes.len().checked_sub(distance).ok_or(Sequence)?;
        if distance == 1 {
            self.bytes.resize(self.bytes.len() + n, self.bytes[from]);
            return Ok(());
        }
        while n > 0 {
            let count = n.min(self.bytes.len() - from);
            self.bytes.extend_from_within(from..from + count);
            n -= count;
        }
        Ok(())
    }
    pub(crate) fn compressed(
        &mut self,
        mut src: &[u8],
        tables: &mut Tables,
        buf: &mut Vec<u8>,
    ) -> Fallible<()> {
        literals(&mut src, tables, buf, self)?;
        let mut lit = buf.as_slice();
        let count = setup(&mut src, tables)?;
        if count > self.max / 3 {
            return Err(Block);
        }
        if count > 0 {
            let mut stream = Sequences::start(src, tables.seq.as_ref().ok_or(Entropy)?)?;
            // In whole-buffer mode the destination can contain older
            // frames. Streaming mode can retain only part of this frame.
            let history = self
                .start
                .min(usize::try_from(self.frame_size).unwrap_or(usize::MAX));
            for index in 0..count {
                let (l, m, raw) =
                    stream.read(tables.seq.as_ref().ok_or(Entropy)?, index + 1 == count)?;
                let distance = tables.offset(raw, l == 0)?;
                // Fixed-size copies avoid two variable-length copies on
                // short, non-overlapping matches. Both writes fit the
                // window history, block budget and existing allocation.
                // Truncation exposes only the requested prefix.
                let pos = self.bytes.len();
                let ahead = pos - self.start;
                #[expect(
                    clippy::needless_bitwise_bool,
                    reason = "evaluate independent bounds together in the short-match loop"
                )]
                if (l <= 8)
                    & (m <= 64)
                    & (distance >= 64)
                    & (distance as u64 <= self.window)
                    & (distance <= history + ahead + l)
                    & (lit.len() >= 8)
                    & (self.bytes.capacity() - pos >= 72)
                    & (ahead + 72 <= self.max.min(self.allowed))
                {
                    self.bytes.extend_from_slice(&lit[..8]);
                    self.bytes.truncate(pos + l);
                    lit = &lit[l..];
                    let start = pos + l - distance;
                    self.bytes.extend_from_within(start..start + 64);
                    self.bytes.truncate(pos + l + m);
                    continue;
                }
                self.room(l + m)?;
                self.bytes
                    .extend_from_slice(entropy::take(&mut lit, l).map_err(|_cause| Sequence)?);
                self.copy(distance, m)?;
            }
            stream.bits.end()?;
        } else if !src.is_empty() {
            return Err(Entropy);
        }
        self.room(lit.len())?;
        self.bytes.extend_from_slice(lit);
        Ok(())
    }
}
