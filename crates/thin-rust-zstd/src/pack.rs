// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

#![expect(
    clippy::cast_possible_truncation,
    reason = "only low bytes, bounded symbols and state indices are emitted"
)]
use crate::entropy::{DEFAULTS, Fse, LB, LL, MB, ML};
use alloc::vec::Vec;

mod select;
pub(crate) use select::History;

struct Bits<'a> {
    out: &'a mut Vec<u8>,
    word: u64,
    used: u8,
}
impl<'a> Bits<'a> {
    fn new(out: &'a mut Vec<u8>) -> Self {
        Self {
            out,
            word: 0,
            used: 0,
        }
    }
    #[inline]
    fn put(&mut self, x: u32, n: u8) {
        self.word |= (u64::from(x) & ((1 << n) - 1)) << self.used;
        self.used += n;
        if self.used >= 32 {
            self.out.extend_from_slice(&self.word.to_le_bytes()[..4]);
            self.word >>= 32;
            self.used -= 32;
        }
    }
    fn flush(self) {
        self.out
            .extend_from_slice(&self.word.to_le_bytes()[..usize::from(self.used.div_ceil(8))]);
    }
    fn end(mut self) {
        self.put(1, 1);
        self.flush();
    }
}

// Invert each decoding interval by indexing the states of a symbol in ascending order.
#[derive(Clone, Debug)]
struct Inverse {
    log: u8,
    base: [u16; 53],
    counts: [u16; 53],
    index: [u16; 512],
}
impl Inverse {
    const fn new(f: &Fse) -> Self {
        let mut this = Self {
            log: f.log,
            base: [0; 53],
            counts: [0; 53],
            index: [0; 512],
        };
        let size = 1 << f.log;
        let mut i = 0;
        while i < size {
            this.counts[f.rows[i].sym as usize] += 1;
            i += 1;
        }
        i = 1;
        while i < 53 {
            this.base[i] = this.base[i - 1] + this.counts[i - 1];
            i += 1;
        }
        let mut slot = this.base;
        i = 0;
        while i < size {
            let s = f.rows[i].sym as usize;
            this.index[slot[s] as usize] = i as u16;
            slot[s] += 1;
            i += 1;
        }
        this
    }
    #[inline]
    fn push(&self, b: &mut Bits<'_>, symbol: u8, next: Option<u16>) -> u16 {
        if let Some(state) = next {
            let (index, width) = self.advance(symbol, state);
            b.put(u32::from(state), width);
            index
        } else {
            self.first(symbol)
        }
    }
    fn first(&self, symbol: u8) -> u16 {
        self.index[usize::from(self.base[usize::from(symbol)])]
    }
    #[inline]
    fn advance(&self, symbol: u8, state: u16) -> (u16, u8) {
        let s = usize::from(symbol);
        let count = self.counts[s];
        let v = state + (1 << self.log);
        let mut width = self.log - count.ilog2() as u8;
        width -= u8::from(v >> width < count);
        let pos = self.base[s] + ((v >> width) - count);
        (self.index[usize::from(pos)], width)
    }
}
static INVERSE: [Inverse; 3] = [
    Inverse::new(&DEFAULTS[0]),
    Inverse::new(&DEFAULTS[1]),
    Inverse::new(&DEFAULTS[2]),
];

fn field(remaining: u32, freq: u32) -> (u32, u8) {
    let n = (remaining + 1).ilog2() as u8;
    let cut = (2 << n) - remaining - 2;
    let v = freq + 1;
    (
        if v >= 1 << n { v + cut } else { v },
        n + u8::from(v >= cut),
    )
}

pub(crate) fn describe(dest: &mut Vec<u8>, log: u8, counts: &[i16]) {
    let mut bits = Bits::new(dest);
    bits.put(u32::from(log - 5), 4);
    let mut remaining = 1u32 << log;
    let mut i = 0;
    while remaining != 0 {
        let freq = u32::from(counts[i].unsigned_abs());
        i += 1;
        let (v, width) = field(remaining, freq);
        bits.put(v, width);
        remaining -= freq;
        if freq == 0 {
            let mut zeros = 0;
            while counts[i] == 0 {
                zeros += 1;
                i += 1;
                if zeros == 3 {
                    bits.put(3, 2);
                    zeros = 0;
                }
            }
            bits.put(zeros, 2);
        }
    }
    bits.flush();
}

// Partition the remaining mass after assigning one state to each present symbol.
fn normalized(hist: &[u32; 53], n: u32, log: u8) -> [i16; 53] {
    let mut counts = [0; 53];
    let mut space = 1u32 << log;
    let mut total = n;
    for &c in hist {
        space -= u32::from(c != 0);
    }
    for (out, &freq) in counts.iter_mut().zip(hist) {
        if freq != 0 {
            let extra = (freq * space + total / 2) / total;
            *out = 1 + i16::try_from(extra).unwrap_or_default();
            total -= freq;
            space -= extra;
        }
    }
    counts
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Sequence {
    codes: [u8; 3],
    ll: u16,
    ml: u16,
    offset: u32,
}
impl Sequence {
    pub(crate) fn new(ll: usize, ml: usize, offset: u32) -> Self {
        let ll = ll as u32;
        let ml = ml as u32;
        let l = if ll < 16 {
            ll as u8
        } else {
            LL.partition_point(|&x| x <= ll) as u8 - 1
        };
        let m = if ml < 35 {
            (ml - 3) as u8
        } else {
            ML.partition_point(|&x| x <= ml) as u8 - 1
        };
        Self {
            codes: [l, offset.ilog2() as u8, m],
            ll: (ll - LL[l as usize]) as u16,
            ml: (ml - ML[m as usize]) as u16,
            offset,
        }
    }
}
fn send(out: &mut Vec<u8>, seq: &[Sequence], tables: &[&Inverse; 3]) {
    let mut b = Bits::new(out);
    let mut states = [None; 3];
    for s in seq.iter().rev() {
        for i in [1, 2, 0] {
            states[i] = Some(tables[i].push(&mut b, s.codes[i], states[i]));
        }
        let [l, o, m] = s.codes;
        b.put(u32::from(s.ll), LB[l as usize]);
        b.put(u32::from(s.ml), MB[m as usize]);
        b.put(s.offset, o);
    }
    for i in [2, 1, 0] {
        b.put(u32::from(states[i].unwrap_or_default()), tables[i].log);
    }
    b.end();
}

fn prefix(out: &mut Vec<u8>, n: usize) {
    if n < 128 {
        out.push(n as u8);
    } else if n < 0x7f00 {
        out.extend_from_slice(&[128 + (n >> 8) as u8, n as u8]);
    } else {
        out.push(255);
        out.extend_from_slice(&((n - 0x7f00) as u16).to_le_bytes());
    }
}

fn precision(n: usize, stream: usize) -> u8 {
    if n > 512 {
        8
    } else if stream == 1 {
        5
    } else {
        6
    }
}

fn histograms(seq: &[Sequence]) -> [[u32; 53]; 3] {
    let mut hist = [[0u32; 53]; 3];
    for s in seq {
        for (row, sym) in hist.iter_mut().zip(s.codes) {
            row[sym as usize] += 1;
        }
    }
    hist
}

pub(crate) fn sequences(out: &mut Vec<u8>, seq: &[Sequence], other: &mut Vec<u8>, fast: bool) {
    let n = seq.len();
    prefix(out, n);
    if n == 0 {
        return;
    }
    let start = out.len();
    // On large sequence sets the per-symbol savings usually cover the
    // description. The stable profile prices both from twelve sequences.
    let adaptive = fast && n > 512;
    if !adaptive {
        out.push(0);
        send(out, seq, &[&INVERSE[0], &INVERSE[1], &INVERSE[2]]);
    }
    if n < 12 {
        return;
    }
    let hist = histograms(seq);
    other.clear();
    other.push(0);
    let tables: [Inverse; 3] = core::array::from_fn(|i| {
        let first = seq[0].codes[i];
        if hist[i][first as usize] as usize == n {
            other[0] |= 1 << (6 - 2 * i);
            other.push(first);
            Inverse::new(&Fse::single(first))
        } else {
            let log = precision(n, i);
            let counts = normalized(&hist[i], n as u32, log);
            other[0] |= 2 << (6 - 2 * i);
            describe(other, log, &counts);
            Inverse::new(&Fse::build(log, &counts))
        }
    });
    send(other, seq, &[&tables[0], &tables[1], &tables[2]]);
    if adaptive || other.len() < out.len() - start {
        out.truncate(start);
        out.extend_from_slice(other);
    }
}

pub(crate) fn write_weights(out: &mut Vec<u8>, w: &[u8]) -> bool {
    if w.len() <= 128 {
        out.push(127 + w.len() as u8);
        for pair in w.chunks(2) {
            out.push(pair[0] << 4 | pair.get(1).copied().unwrap_or(0));
        }
        return true;
    }
    let start = out.len();
    out.push(0);
    let mut hist = [0; 53];
    for &x in w {
        hist[x as usize] += 1;
    }
    // Ensure the terminal states require at least one bit even for a uniform tree.
    hist[0] += 1;
    hist[1] += 1;
    let counts = normalized(&hist, w.len() as u32 + 2, 5);
    describe(out, 5, &counts);
    let table = Inverse::new(&Fse::build(5, &counts));
    let mut b = Bits::new(out);
    let mut states = [None; 2];
    for (i, &sym) in w.iter().enumerate().rev() {
        states[i % 2] = Some(table.push(&mut b, sym, states[i % 2]));
    }
    for state in states.into_iter().rev() {
        b.put(u32::from(state.unwrap_or_default()), 5);
    }
    b.end();
    let len = out.len() - start - 1;
    out[start] = len as u8;
    len < 128
}

fn build_codes(data: &[u8], out: &mut Vec<u8>) -> Option<[(u16, u8); 256]> {
    let mut hist = [0u32; 256];
    for &x in data {
        hist[x as usize] += 1;
    }
    let mut nodes = [(0u32, 0usize); 511];
    let mut count = 0;
    let mut last = 0;
    for (i, &freq) in hist.iter().enumerate() {
        if freq != 0 {
            nodes[count] = (freq, i);
            last = i;
            count += 1;
        }
    }
    if count < 2 {
        return None;
    }
    nodes[..count].sort_unstable();
    let mut parent = [0; 511];
    let (mut leaf, mut pair) = (0, count);
    for next in count..2 * count - 1 {
        let mut sum = 0;
        for _ in 0..2 {
            let i = if leaf < count && (pair == next || nodes[leaf].0 <= nodes[pair].0) {
                leaf += 1;
                leaf - 1
            } else {
                pair += 1;
                pair - 1
            };
            parent[i] = next;
            sum += nodes[i].0;
        }
        nodes[next].0 = sum;
    }
    let mut depth = [0u8; 511];
    let mut log = 0;
    for i in (0..2 * count - 2).rev() {
        depth[i] = depth[parent[i]] + 1;
        log = log.max(depth[i]);
        if log > 11 {
            return None;
        }
    }
    let mut weights = [0; 256];
    for i in 0..count {
        weights[nodes[i].1] = log + 1 - depth[i];
    }
    if !write_weights(out, &weights[..last]) {
        return None;
    }
    let mut codes = [(0u16, 0u8); 256];
    let mut start = 0;
    for w in 1..=log {
        for (i, &v) in weights.iter().enumerate() {
            if v == w {
                codes[i] = (start >> (w - 1), log + 1 - w);
                start += 1 << (w - 1);
            }
        }
    }
    Some(codes)
}

fn huffman(data: &[u8], out: &mut Vec<u8>, previous: &[u8]) -> Option<core::ops::Range<usize>> {
    let n = data.len();
    let (format, width, bits) = if n < 1024 {
        (0, 3, 10)
    } else if n < 16384 {
        (2, 4, 14)
    } else {
        (3, 5, 18)
    };
    out.clear();
    out.resize(width, 0);
    let codes = build_codes(data, out)?;
    let repeat = &out[width..] == previous;
    if repeat {
        out.truncate(width);
    }
    let jumps = out.len();
    let stride = if format == 0 {
        n
    } else {
        out.resize(jumps + 6, 0);
        n.div_ceil(4)
    };
    for (index, part) in data.chunks(stride).enumerate() {
        let start = out.len();
        let mut b = Bits::new(out);
        for &x in part.iter().rev() {
            let (code, len) = codes[x as usize];
            b.put(u32::from(code), len);
        }
        b.end();
        if format != 0 && index < 3 {
            let size = u16::try_from(out.len() - start).ok()?;
            out[jumps + 2 * index..jumps + 2 * index + 2].copy_from_slice(&size.to_le_bytes());
        }
    }
    let size = out.len() - width;
    if size >= n {
        return None;
    }
    let tag =
        (2 + u64::from(repeat)) | (format << 2) | ((n as u64) << 4) | ((size as u64) << (bits + 4));
    out[..width].copy_from_slice(&tag.to_le_bytes()[..width]);
    Some(width..jumps)
}
pub(crate) fn literals(
    data: &[u8],
    out: &mut Vec<u8>,
    other: &mut Vec<u8>,
    previous: &[u8],
) -> core::ops::Range<usize> {
    let n = data.len();
    let rle = n > 1 && data.iter().all(|&x| x == data[0]);
    if !rle
        && n >= 96
        && let Some(tree) = huffman(data, other, previous)
    {
        out.extend_from_slice(other);
        return tree;
    }
    let (shift, format, width) = if n < 32 {
        (3, 0, 1)
    } else if n < 4096 {
        (4, 4, 2)
    } else {
        (4, 12, 3)
    };
    let tag = (n << shift) | format | usize::from(rle);
    out.extend_from_slice(&tag.to_le_bytes()[..width]);
    out.extend_from_slice(if rle { &data[..1] } else { data });
    0..0
}
