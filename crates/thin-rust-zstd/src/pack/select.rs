// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Price each alphabet in bits. The payload shares one end bit and
//! one rounding step, so independent minima attain the shortest section.
use super::{
    Fse, INVERSE, Inverse, LL, ML, Sequence, describe, field, histograms, normalized, precision,
    prefix, send,
};
use crate::{Fallible, PreparedDictionary, entropy::LOG, reserve};
use alloc::vec::Vec;

type Counts = [i16; 53];
type Histogram = [u32; 53];

#[derive(Debug, Default)]
pub(crate) struct History(Vec<Inverse>);
impl History {
    pub(crate) fn prepare(&mut self) -> Fallible<()> {
        let extra = 3 - self.0.len();
        reserve(&mut self.0, extra)
    }

    pub(crate) fn bytes(&self) -> usize {
        self.0.capacity() * size_of::<Inverse>()
    }

    pub(crate) fn start(&mut self, dict: Option<&PreparedDictionary<'_>>) -> Fallible<()> {
        self.0.clear();
        self.prepare()?;
        if let Some(tables) = dict.and_then(|d| d.tables.seq.as_ref()) {
            for (i, table) in tables.iter().enumerate() {
                // Preserve the dictionary's state order, including negative units.
                let mut f = Fse::single(0);
                f.log = table.log;
                for (row, code) in f.rows[..1 << f.log].iter_mut().zip(&table.rows) {
                    row.sym = match i {
                        0 => LL.partition_point(|&v| v < code.value) as u8,
                        1 => code.extra,
                        _ => ML.partition_point(|&v| v < code.value) as u8,
                    };
                }
                self.0.push(Inverse::new(&f));
            }
        }
        Ok(())
    }

    // Commit only if the complete compressed payload beats the raw block.
    pub(crate) fn write(
        &mut self,
        out: &mut Vec<u8>,
        seq: &[Sequence],
        scratch: &mut Vec<u8>,
        level: i32,
        raw: usize,
    ) {
        prefix(out, seq.len());
        if seq.is_empty() {
            return;
        }
        let hist = histograms(seq);
        let tag = out.len();
        out.push(0);
        let tables: [Inverse; 3] = core::array::from_fn(|i| {
            let trace = Trace {
                seq,
                stream: i,
                hist: &hist[i],
            };
            let winner = trace.select(self.0.get(i), level, scratch);
            out[tag] |= winner.mode << (6 - 2 * i);
            match winner.mode {
                1 => out.push(seq[0].codes[i]),
                2 => describe(out, winner.table.log, &winner.counts),
                _ => {}
            }
            winner.table
        });
        send(out, seq, &tables.each_ref());
        if out.len() < raw {
            self.0.clear();
            self.0.extend(tables);
        }
    }
}

struct Choice {
    table: Inverse,
    mode: u8,
    counts: Counts,
    bits: usize,
}

struct Trace<'a> {
    seq: &'a [Sequence],
    stream: usize,
    hist: &'a Histogram,
}
impl Trace<'_> {
    // Independent state chains share the symbol load. A single lane
    // covers predefined tables, repeats and partial batches.
    fn costs<const N: usize>(&self, tables: [&Inverse; N], bytes: [usize; N]) -> [usize; N] {
        let mut bits = core::array::from_fn(|i| bytes[i] * 8 + usize::from(tables[i].log));
        if let Some((last, rest)) = self.seq.split_last() {
            let mut states = tables.map(|t| t.first(last.codes[self.stream]));
            for s in rest.iter().rev() {
                let sym = s.codes[self.stream];
                for i in 0..N {
                    let (next, width) = tables[i].advance(sym, states[i]);
                    bits[i] += usize::from(width);
                    states[i] = next;
                }
            }
        }
        bits
    }

    fn batch<const N: usize>(
        &self,
        best: &mut Choice,
        candidates: &[(u8, Counts); N],
        scratch: &mut Vec<u8>,
    ) {
        let mut bytes = [0; N];
        let tables: [Inverse; N] = core::array::from_fn(|i| {
            let (log, counts) = &candidates[i];
            scratch.clear();
            describe(scratch, *log, counts);
            bytes[i] = scratch.len();
            Inverse::new(&Fse::build(*log, counts))
        });
        let costs = self.costs(tables.each_ref(), bytes);
        for (i, &bits) in costs.iter().enumerate() {
            if bits < best.bits {
                *best = Choice {
                    table: tables[i].clone(),
                    mode: 2,
                    counts: candidates[i].1,
                    bits,
                };
            }
        }
    }

    fn compare(&self, best: &mut Choice, candidates: &[(u8, Counts)], scratch: &mut Vec<u8>) {
        let (groups, tail) = candidates.as_chunks::<4>();
        for group in groups {
            self.batch(best, group, scratch);
        }
        let (pairs, tail) = tail.as_chunks::<2>();
        for pair in pairs {
            self.batch(best, pair, scratch);
        }
        if let [last] = tail {
            self.batch(best, core::array::from_ref(last), scratch);
        }
    }

    fn select(&self, previous: Option<&Inverse>, level: i32, scratch: &mut Vec<u8>) -> Choice {
        let i = self.stream;
        let mut best = Choice {
            table: INVERSE[i].clone(),
            mode: 0,
            counts: [0; 53],
            bits: self.costs([&INVERSE[i]], [0])[0],
        };
        if let Some(table) = previous
            && self
                .hist
                .iter()
                .zip(table.counts)
                .all(|(&f, q)| f == 0 || q != 0)
        {
            let bits = if table.log == 0 {
                0
            } else {
                self.costs([table], [0])[0]
            };
            if bits < best.bits {
                best = Choice {
                    table: table.clone(),
                    mode: 3,
                    counts: [0; 53],
                    bits,
                };
            }
        }
        let n = self.seq.len();
        let first = self.seq[0].codes[i];
        if self.hist[usize::from(first)] as usize == n {
            if best.bits > 8 {
                best = Choice {
                    table: Inverse::new(&Fse::single(first)),
                    mode: 1,
                    counts: [0; 53],
                    bits: 8,
                };
            }
            return best;
        }
        let log = precision(n, i);
        // One baseline plus two proposals at each of at most five precisions.
        let mut list = [(0, [0; 53]); 11];
        list[0] = (log, normalized(self.hist, n as u32, log));
        let mut used = 1;
        if level >= 7 {
            let mut kl = Allocation::new(self.hist);
            for log in 5..=LOG[i] {
                let Some(q) = kl.fill(log) else {
                    continue;
                };
                if (log, q) != list[0] {
                    list[used] = (log, q);
                    used += 1;
                }
                if level >= 13 {
                    let model = priced(self.hist, log, &q);
                    if model != q && (log, model) != list[0] {
                        list[used] = (log, model);
                        used += 1;
                    }
                }
            }
        }
        self.compare(&mut best, &list[..used], scratch);
        if level >= 19 && best.mode == 2 {
            self.refine(&mut best, scratch);
        }
        best
    }

    fn refine(&self, best: &mut Choice, scratch: &mut Vec<u8>) {
        // Explore both directions between successive supported symbols.
        let center = best.counts;
        let log = best.table.log;
        let mut prev = None;
        let mut trials = [(log, center); 12];
        let mut used = 0;
        'outer: for (b, &amount) in center.iter().enumerate() {
            if amount == 0 {
                continue;
            }
            if let Some(a) = prev {
                for (from, to) in [(a, b), (b, a)] {
                    if center[from] > 1 {
                        let mut trial = center;
                        trial[from] -= 1;
                        trial[to] += 1;
                        trials[used].1 = trial;
                        used += 1;
                        if used == trials.len() {
                            break 'outer;
                        }
                    }
                }
            }
            prev = Some(b);
        }
        self.compare(best, &trials[..used], scratch);
    }
}

// A fixed tournament tree updates just the six ancestors of the
// winning symbol. The lower index wins ties. Reuse each allocation
// as the starting point for the next larger table.
struct Allocation<'a> {
    hist: &'a Histogram,
    q: Counts,
    mass: i16,
    gain: [u64; 64],
    winner: [usize; 128],
}
impl<'a> Allocation<'a> {
    fn new(hist: &'a Histogram) -> Self {
        let q = hist.map(|f| i16::from(f != 0));
        let mut tree = Self {
            hist,
            q,
            mass: q.iter().sum(),
            gain: [0; 64],
            winner: [0; 128],
        };
        for (i, slot) in tree.winner[64..].iter_mut().enumerate() {
            *slot = i;
        }
        for (g, &f) in tree.gain.iter_mut().zip(hist) {
            *g = u64::from(f) * ONE;
        }
        for i in (1..64).rev() {
            tree.update(i);
        }
        tree
    }
    fn update(&mut self, i: usize) {
        let a = self.winner[2 * i];
        let b = self.winner[2 * i + 1];
        self.winner[i] = if self.gain[a] >= self.gain[b] { a } else { b };
    }
    fn fill(&mut self, log: u8) -> Option<Counts> {
        if self.mass > 1 << log {
            return None;
        }
        while self.mass < 1 << log {
            let s = self.winner[1];
            self.q[s] += 1;
            self.mass += 1;
            // At least two symbols have positive mass.
            let k = usize::from(self.q[s].unsigned_abs());
            self.gain[s] = u64::from(self.hist[s]) * (LOG2[k + 1] - LOG2[k]);
            let mut node = 32 + s / 2;
            while node != 0 {
                self.update(node);
                node /= 2;
            }
        }
        Some(self.q)
    }
}

// Q40 log2 by repeated squaring in Q63. At most 32768 matches per
// block and nine bits per match keep the summed objective below 2^60.
const ONE: u64 = 1 << 40;
static LOG2: [u64; 513] = {
    let mut logs = [0; 513];
    let mut n = 1usize;
    while n <= 512 {
        let exp = n.ilog2();
        let mut value = (n as u128) << (63 - exp);
        let mut log = exp as u64;
        let mut bit = 0;
        while bit < 40 {
            value = (value * value) >> 63;
            let carry = value >> 64;
            log = log * 2 + carry as u64;
            value >>= carry;
            bit += 1;
        }
        logs[n] = log;
        n += 1;
    }
    logs
};

// For each prefix retain the cheapest path at each mass deviation
// (-2 through +2) and header residue. The first four bits carry the log.
// All counts are positive on the observed support. The KL path is feasible.
fn priced(hist: &Histogram, log: u8, center: &Counts) -> Counts {
    const MID: usize = 16;
    let mut paths = [[0u8; 40]; 53];
    let mut old = [u64::MAX; 40];
    old[MID + 4] = 4 * ONE;
    let mut remaining = 1usize << log;
    let mut zeros = 0;
    for (i, &count) in center.iter().enumerate() {
        if count == 0 {
            zeros += 1;
            continue;
        }
        let mass = usize::from(count.unsigned_abs());
        let mut new = [u64::MAX; 40];
        for (a, costs) in old.as_chunks::<8>().0.iter().enumerate() {
            if remaining + 2 <= a || costs.iter().all(|&x| x == u64::MAX) {
                continue;
            }
            let left = (remaining + 2 - a) as u32;
            let run = if zeros == 0 {
                0
            } else {
                usize::from(field(left, 0).1) + 2 * (1 + (zeros - 1) / 3)
            };
            for b in 0..5 {
                if mass + b <= a || mass + b - a > left as usize {
                    continue;
                }
                let q = mass + b - a;
                let width = run + usize::from(field(left, q as u32).1);
                let delta = width as u64 * ONE + u64::from(hist[i]) * (LOG2[1 << log] - LOG2[q]);
                for (r, &cost) in costs.iter().enumerate() {
                    let slot = b * 8 + (r + width) % 8;
                    let price = cost.saturating_add(delta);
                    if price < new[slot] {
                        new[slot] = price;
                        paths[i][slot] = (a * 8 + r) as u8;
                    }
                }
            }
        }
        old = new;
        remaining -= mass;
        zeros = 0;
    }
    let padded = |j: usize| old[j].saturating_add(((8 - j % 8) % 8) as u64 * ONE);
    let mut end = MID;
    for j in MID + 1..MID + 8 {
        if padded(j) < padded(end) {
            end = j;
        }
    }
    let mut result = *center;
    for (i, q) in result.iter_mut().enumerate().rev() {
        if *q != 0 {
            let before = usize::from(paths[i][end]);
            *q += i16::from((end / 8) as u8) - i16::from((before / 8) as u8);
            end = before;
        }
    }
    result
}

#[cfg(test)]
mod tests;
