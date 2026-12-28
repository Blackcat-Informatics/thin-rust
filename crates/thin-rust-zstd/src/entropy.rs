// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

#![expect(
    clippy::cast_possible_truncation,
    reason = "states occupy at most nine bits, symbols eight, literal codes eleven and fields at most 32"
)]
use crate::{ErrorKind::Entropy, Fallible, frame::word};

pub(crate) fn take<'a>(src: &mut &'a [u8], n: usize) -> Fallible<&'a [u8]> {
    let (part, rest) = src.split_at_checked(n).ok_or(Entropy)?;
    *src = rest;
    Ok(part)
}
pub(crate) fn byte(src: &mut &[u8]) -> Fallible<u8> {
    Ok(take(src, 1)?[0])
}

// RFC 8878 sections 3.1.1.3.2.1.1 and 3.1.1.3.2.2.
pub(crate) const LL: [u32; 36] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 18, 20, 22, 24, 28, 32, 40, 48, 64,
    128, 256, 512, 1024, 2048, 4096, 8192, 16384, 32768, 65536,
];
pub(crate) const ML: [u32; 53] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27,
    28, 29, 30, 31, 32, 33, 34, 35, 37, 39, 41, 43, 47, 51, 59, 67, 83, 99, 131, 259, 515, 1027,
    2051, 4099, 8195, 16387, 32771, 65539,
];
pub(crate) const fn widths<const N: usize>(bases: &[u32; N]) -> [u8; N] {
    let mut a = [16; N];
    let mut i = 0;
    while i + 1 < N {
        a[i] = (bases[i + 1] - bases[i]).ilog2() as u8;
        i += 1;
    }
    a
}
pub(crate) const LB: [u8; 36] = widths(&LL);
pub(crate) const MB: [u8; 53] = widths(&ML);
pub(crate) const DEFAULTS: [Fse; 3] = [
    Fse::build(
        6,
        &[
            4, 3, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 3, 2, 1, 1,
            1, 1, 1, -1, -1, -1, -1,
        ],
    ),
    Fse::build(
        5,
        &[
            1, 1, 1, 1, 1, 1, 2, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, -1, -1, -1, -1,
            -1,
        ],
    ),
    Fse::build(
        6,
        &[
            1, 4, 3, 2, 2, 2, 2, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
            1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, -1, -1, -1, -1, -1, -1, -1,
        ],
    ),
];
pub(crate) const MAX: [u8; 3] = [35, 31, 52];
pub(crate) const LOG: [u8; 3] = [9, 8, 9];

pub(crate) struct Reverse<'a> {
    src: &'a [u8],
    pub left: usize,
}
impl<'a> Reverse<'a> {
    pub(crate) fn new(src: &'a [u8]) -> Fallible<Self> {
        let last = *src.last().filter(|&&b| b != 0).ok_or(Entropy)?;
        Ok(Self {
            src,
            left: (src.len() - 1) * 8 + last.ilog2() as usize,
        })
    }
    #[inline]
    pub(crate) fn window(&self) -> u64 {
        let end = self.left.div_ceil(8);
        let mut raw = [0; 8];
        if end >= 8 {
            raw.copy_from_slice(&self.src[end - 8..end]);
        } else {
            raw[8 - end..].copy_from_slice(&self.src[..end]);
        }
        u64::from_le_bytes(raw) << (self.left.wrapping_neg() & 7)
    }
    #[inline]
    fn peek(&self, n: usize) -> u32 {
        (self.window() >> (64 - n)) as u32
    }
    // The first bit may be seven bits into the window. Read three fields
    // with one load whenever their combined width leaves that much room.
    #[inline]
    pub(crate) fn three(&mut self, a: u8, b: u8, c: u8) -> Fallible<[u32; 3]> {
        let width = a + b + c;
        if width > 57 {
            return Ok([self.read(a)?, self.read(b)?, self.read(c)?]);
        }
        let word = self.window();
        self.left = self.left.checked_sub(usize::from(width)).ok_or(Entropy)?;
        let get = |start: u8, n: u8| ((word << start) >> (63 - n)) as u32 >> 1;
        Ok([get(0, a), get(a, b), get(a + b, c)])
    }
    #[inline]
    pub(crate) fn read(&mut self, n: u8) -> Fallible<u32> {
        if n == 0 {
            return Ok(0);
        }
        let width = n as usize;
        if width > self.left {
            return Err(Entropy);
        }
        let x = self.peek(width);
        self.left -= width;
        Ok(x)
    }
    pub(crate) fn end(self) -> Fallible<()> {
        if self.left == 0 { Ok(()) } else { Err(Entropy) }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Entry {
    pub base: u16,
    pub bits: u8,
    pub sym: u8,
}
#[derive(Clone, Debug)]
pub(crate) struct Fse<T = Entry> {
    pub log: u8,
    pub rows: [T; 512],
}
// Sequence decoding combines the FSE transition and the length or
// offset range in one lookup. Weight decoding only needs the symbol.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Code {
    pub value: u32,
    pub base: u16,
    pub bits: u8,
    pub extra: u8,
}
impl Fse<Code> {
    pub(crate) const fn from_symbols(table: &Fse, stream: usize) -> Self {
        let mut rows = [Code {
            value: 0,
            base: 0,
            bits: 0,
            extra: 0,
        }; 512];
        let mut i = 0;
        while i < 1 << table.log {
            let Entry { base, bits, sym } = table.rows[i];
            let index = sym as usize;
            let (value, extra) = match stream {
                0 => (LL[index], LB[index]),
                1 => (1 << sym, sym),
                _ => (ML[index], MB[index]),
            };
            rows[i] = Code {
                value,
                base,
                bits,
                extra,
            };
            i += 1;
        }
        Self {
            log: table.log,
            rows,
        }
    }
}
pub(crate) static PREDEFINED: [Fse<Code>; 3] = [
    Fse::from_symbols(&DEFAULTS[0], 0),
    Fse::from_symbols(&DEFAULTS[1], 1),
    Fse::from_symbols(&DEFAULTS[2], 2),
];
impl Fse {
    pub(crate) const fn single(sym: u8) -> Self {
        Self {
            log: 0,
            rows: [Entry {
                base: 0,
                bits: 0,
                sym,
            }; 512],
        }
    }
    // The counts have absolute sum 2^log. Negative unit counts occupy the high suffix.
    pub(crate) const fn build(log: u8, counts: &[i16]) -> Self {
        let mut table = Self::single(0);
        table.log = log;
        let size = 1usize << log;
        let mut next = [0u16; 53];
        let mut high = size;
        let mut i = 0;
        while i < counts.len() {
            next[i] = counts[i].unsigned_abs();
            if counts[i] < 0 {
                high -= 1;
                table.rows[high].sym = i as u8;
            }
            i += 1;
        }
        let mut pos = 0;
        i = 0;
        while i < counts.len() {
            let mut n = counts[i];
            while n > 0 {
                table.rows[pos].sym = i as u8;
                n -= 1;
                loop {
                    pos = (pos + size / 2 + size / 8 + 3) & (size - 1);
                    if pos < high {
                        break;
                    }
                }
            }
            i += 1;
        }
        i = 0;
        while i < size {
            let sym = table.rows[i].sym as usize;
            let rank = next[sym];
            next[sym] += 1;
            let bits = log - rank.ilog2() as u8;
            table.rows[i].bits = bits;
            table.rows[i].base = (rank << bits) - size as u16;
            i += 1;
        }
        table
    }
    pub(crate) fn parse(src: &mut &[u8], max: u8, max_log: u8) -> Fallible<Self> {
        let log = (src.first().ok_or(Entropy)? & 15) + 5;
        if log > max_log {
            return Err(Entropy);
        }
        let mut remaining = 1usize << log;
        let mut counts = [0i16; 53];
        let mut at = 4;
        let mut i = 0;
        let mut get = |n: usize| -> Fallible<usize> {
            if (at + n).div_ceil(8) > src.len() {
                return Err(Entropy);
            }
            let v = (word(&src[at / 8..]) >> (at % 8)) as usize & ((1 << n) - 1);
            at += n;
            Ok(v)
        };
        while remaining != 0 {
            if i > usize::from(max) {
                return Err(Entropy);
            }
            let bits = (remaining + 1).ilog2() as usize;
            let cut = (2 << bits) - remaining - 2;
            let mut v = get(bits)?;
            if v >= cut && get(1)? == 1 {
                v += (1 << bits) - cut;
            }
            let count = i16::try_from(v).map_err(|_cause| Entropy)? - 1;
            counts[i] = count;
            i += 1;
            remaining -= usize::from(count.unsigned_abs());
            if count == 0 {
                loop {
                    let skip = get(2)?;
                    i += skip;
                    if i > usize::from(max) {
                        return Err(Entropy);
                    }
                    if skip < 3 {
                        break;
                    }
                }
            }
        }
        if counts[..i].iter().filter(|&&c| c != 0).count() < 2 {
            return Err(Entropy);
        }
        take(src, at.div_ceil(8))?;
        Ok(Self::build(log, &counts[..i]))
    }
}
impl Entry {
    #[inline]
    pub(crate) fn step(self, b: &mut Reverse<'_>) -> Fallible<usize> {
        Ok(self.base as usize + b.read(self.bits)? as usize)
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Huffman {
    log: u8,
    table: [(u8, u8); 2048],
}
fn weights(src: &mut &[u8], dest: &mut [u8; 256]) -> Fallible<usize> {
    let head = usize::from(byte(src)?);
    if head >= 128 {
        let n = head - 127;
        let data = take(src, n.div_ceil(2))?;
        for i in 0..n {
            dest[i] = (data[i / 2] >> ((1 - i % 2) * 4)) & 15;
        }
        return Ok(n);
    }
    let mut data = take(src, head)?;
    let table = Fse::parse(&mut data, 11, 6)?;
    let mut b = Reverse::new(data)?;
    let mut states = [b.read(table.log)? as usize, b.read(table.log)? as usize];
    for i in 0..254 {
        let row = table.rows[states[i % 2]];
        dest[i] = row.sym;
        if usize::from(row.bits) > b.left {
            dest[i + 1] = table.rows[states[1 - i % 2]].sym;
            return Ok(i + 2);
        }
        states[i % 2] = row.step(&mut b)?;
    }
    Err(Entropy)
}

impl Huffman {
    pub(crate) fn parse(src: &mut &[u8]) -> Fallible<Self> {
        let mut w = [0; 256];
        let n = weights(src, &mut w)?;
        let mut sum = 0usize;
        for &x in &w[..n] {
            if x > 11 {
                return Err(Entropy);
            }
            sum += (1 << x) >> 1;
        }
        if sum == 0 || sum >= 2048 {
            return Err(Entropy);
        }
        let log = sum.ilog2() as u8 + 1;
        let diff = (1 << log) - sum;
        if !diff.is_power_of_two() {
            return Err(Entropy);
        }
        w[n] = diff.ilog2() as u8 + 1;
        let mut table = [(0, 0); 2048];
        let mut start = 0;
        for weight in 1..=log {
            for (symbol, &x) in w.iter().enumerate() {
                if x == weight {
                    let end = start + (1 << (x - 1));
                    table[start..end].fill((symbol as u8, log + 1 - x));
                    start = end;
                }
            }
            if weight == 1 && start < 2 {
                return Err(Entropy);
            }
        }
        Ok(Self { log, table })
    }
    #[inline]
    fn symbol(&self, bits: &mut Reverse<'_>) -> Fallible<u8> {
        let (symbol, n) = self.table[bits.peek(usize::from(self.log)) as usize];
        bits.left = bits.left.checked_sub(n as usize).ok_or(Entropy)?;
        Ok(symbol)
    }
    pub(crate) fn unpack(&self, src: &[u8], out: &mut [u8]) -> Fallible<()> {
        let mut bits = Reverse::new(src)?;
        for x in out {
            *x = self.symbol(&mut bits)?;
        }
        bits.end()
    }
    // Four independent reverse cursors let the processor overlap dependent
    // lookups. Only the fourth lane can be short. Each must finish exactly.
    pub(crate) fn unpack_four(&self, mut bytes: &[u8], out: &mut [u8]) -> Fallible<()> {
        let sizes = take(&mut bytes, 6)?;
        let mut lane = |i: usize| Reverse::new(take(&mut bytes, word(&sizes[i..i + 2]) as usize)?);
        let mut first = lane(0)?;
        let mut second = lane(2)?;
        let mut third = lane(4)?;
        let mut fourth = Reverse::new(bytes)?;
        let stride = out.len().div_ceil(4);
        let (one, rest) = out.split_at_mut_checked(stride).ok_or(Entropy)?;
        let (two, rest) = rest.split_at_mut_checked(stride).ok_or(Entropy)?;
        let (three, four) = rest.split_at_mut_checked(stride).ok_or(Entropy)?;
        let mut i = 0;
        // Five codes of at most eleven bits fit even at the least
        // favourable alignment. Check each cursor before committing it.
        while i + 5 <= four.len() {
            let mut words = [
                first.window(),
                second.window(),
                third.window(),
                fourth.window(),
            ];
            let mut used = [0usize; 4];
            for k in i..i + 5 {
                let mut lane = |j: usize| {
                    let (sym, n) = self.table[(words[j] >> (64 - self.log)) as usize];
                    words[j] <<= n;
                    used[j] += usize::from(n);
                    sym
                };
                one[k] = lane(0);
                two[k] = lane(1);
                three[k] = lane(2);
                four[k] = lane(3);
            }
            for (cursor, n) in [&mut first, &mut second, &mut third, &mut fourth]
                .into_iter()
                .zip(used)
            {
                cursor.left = cursor.left.checked_sub(n).ok_or(Entropy)?;
            }
            i += 5;
        }
        for j in i..four.len() {
            one[j] = self.symbol(&mut first)?;
            two[j] = self.symbol(&mut second)?;
            three[j] = self.symbol(&mut third)?;
            four[j] = self.symbol(&mut fourth)?;
        }
        for i in four.len()..stride {
            one[i] = self.symbol(&mut first)?;
            two[i] = self.symbol(&mut second)?;
            three[i] = self.symbol(&mut third)?;
        }
        first.end()?;
        second.end()?;
        third.end()?;
        fourth.end()
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Tables {
    pub huff: Option<Huffman>,
    pub seq: Option<[Fse<Code>; 3]>,
    pub reps: [u32; 3],
}
impl Tables {
    pub(crate) const fn new() -> Self {
        Self {
            huff: None,
            seq: None,
            reps: [1, 4, 8],
        }
    }
    #[inline]
    pub(crate) fn offset(&mut self, raw: u32, empty: bool) -> Fallible<usize> {
        let [a, b, c] = self.reps;
        let (first, second, third) = if raw > 3 {
            (raw - 3, a, b)
        } else {
            match raw + u32::from(empty) {
                1 => (a, b, c),
                2 => (b, a, c),
                3 => (c, a, b),
                _ if a > 1 => (a - 1, a, b),
                _ => return Err(crate::ErrorKind::Sequence),
            }
        };
        self.reps = [first, second, third];
        Ok(first as usize)
    }
}
