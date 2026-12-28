// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use super::*;
use crate::{
    entropy::{LB, MB},
    pack::send,
};

#[test]
fn shared_padding_matches_all_mode_combinations() -> Fallible<()> {
    for n in [1, 2, 5, 7, 8, 9, 12, 20, 127, 128, 513] {
        let seq: Vec<_> = (0..n)
            .map(|i| Sequence::new(17 + i % 3, 40, 4 + i as u32 % 5))
            .collect();
        let hist = histograms(&seq);
        let extra: usize = seq
            .iter()
            .map(|s| {
                let [l, o, m] = s.codes;
                usize::from(LB[l as usize] + o + MB[m as usize])
            })
            .sum();
        let mut data = Vec::new();
        prefix(&mut data, n);
        data.push(0);
        let start = data.len();
        let mut minimum = usize::MAX;
        for mask in 0..8 {
            data.truncate(start);
            let mut bits = extra + 1;
            let tables: [Inverse; 3] = core::array::from_fn(|i| {
                let before = data.len();
                let table = if mask & (1 << i) == 0 {
                    INVERSE[i].clone()
                } else {
                    let s = seq[0].codes[i];
                    if hist[i][usize::from(s)] as usize == n {
                        data.push(s);
                        Inverse::new(&Fse::single(s))
                    } else {
                        let log = precision(n, i);
                        let q = normalized(&hist[i], n as u32, log);
                        describe(&mut data, log, &q);
                        Inverse::new(&Fse::build(log, &q))
                    }
                };
                bits += Trace {
                    seq: &seq,
                    stream: i,
                    hist: &hist[i],
                }
                .costs([&table], [data.len() - before])[0];
                table
            });
            send(&mut data, &seq, &tables.each_ref());
            assert_eq!(data.len(), start + bits.div_ceil(8));
            minimum = minimum.min(data.len());
        }
        let mut history = History::default();
        history.start(None)?;
        let mut out = Vec::new();
        history.write(&mut out, &seq, &mut data, 4, usize::MAX);
        assert_eq!(out.len(), minimum);
    }
    Ok(())
}

#[test]
fn repeat_checks_terminal_support_and_only_emitted_blocks_change_history() -> Fallible<()> {
    let mut h = History::default();
    let mut tmp = Vec::new();
    h.start(None)?;
    let mut seq = [Sequence::new(1, 4, 1); 16];
    let mut encode = |h: &mut History, seq: &[Sequence], limit| {
        let mut out = Vec::new();
        h.write(&mut out, seq, &mut tmp, 7, limit);
        out
    };
    assert_eq!(encode(&mut h, &seq, 128)[1], 0x54);
    encode(&mut h, &[Sequence::new(3, 9, 8); 16], 1);
    encode(&mut h, &[], 128);
    assert_eq!(encode(&mut h, &seq, 128)[1], 0xfc);
    seq[15] = Sequence::new(2, 4, 1);
    let modes = encode(&mut h, &seq, 128)[1];
    assert_ne!(modes >> 6, 3);
    assert_eq!(modes & 63, 60);
    h.start(None)?;
    assert_eq!(encode(&mut h, &seq, 128)[1] & 63, 20);
    Ok(())
}

#[test]
fn kl_and_padded_model_match_exhaustive_three_symbol_search() {
    for (a, b, c) in [
        (1, 1, 1),
        (2, 19, 1),
        (250, 5, 11),
        (1, 3, 509),
        (13, 8, 32),
    ] {
        let mut hist = [0; 53];
        hist[1] = a;
        hist[6] = b;
        hist[23] = c;
        let Some(center) = Allocation::new(&hist).fill(5) else {
            unreachable!()
        };
        let model = priced(&hist, 5, &center);
        let score = |q: &Counts| {
            let mut header = Vec::new();
            describe(&mut header, 5, q);
            let loss: u64 = [1, 6, 23]
                .iter()
                .map(|&i| u64::from(hist[i]) * (5 * ONE - LOG2[usize::from(q[i].unsigned_abs())]))
                .sum();
            (loss, loss + 8 * ONE * header.len() as u64)
        };
        let mut best = (u64::MAX, u64::MAX);
        for x in 1..31 {
            for y in 1..32 - x {
                let mut q = [0; 53];
                q[1] = x;
                q[6] = y;
                q[23] = 32 - x - y;
                let (kl, full) = score(&q);
                best.0 = best.0.min(kl);
                if x.abs_diff(center[1]) <= 2 && q[23].abs_diff(center[23]) <= 2 {
                    best.1 = best.1.min(full);
                }
            }
        }
        assert_eq!((score(&center).0, score(&model).1), best);
    }
}

#[test]
fn lowest_terminal_row_minimizes_bits_with_one_bit_spread() {
    for q in 1..32 {
        let f = Fse::build(5, &[q, 32 - q]);
        let table = Inverse::new(&f);
        for pattern in 0..=255 {
            let last = pattern & 1;
            let mut minimum = usize::MAX;
            let mut maximum = 0;
            for start in 0..32u16 {
                if f.rows[usize::from(start)].sym != last {
                    continue;
                }
                let mut state = start;
                let mut bits = 0;
                for k in 1..8 {
                    let (next, width) = table.advance((pattern >> k) & 1, state);
                    bits += usize::from(width);
                    state = next;
                }
                if start == table.first(last) {
                    minimum = bits;
                }
                assert!(bits >= minimum);
                maximum = maximum.max(bits);
            }
            assert!(maximum <= minimum + 1);
        }
    }
}

#[test]
fn dictionary_repeat_preserves_signed_state_order() -> Fallible<()> {
    use crate::entropy::Tables;
    let mut tables = Tables::new();
    let f = Fse::build(5, &[29, -1, 2]);
    tables.seq = Some(core::array::from_fn(|i| Fse::from_symbols(&f, i)));
    let dictionary = PreparedDictionary {
        history: b"abcdefgh",
        tables,
        id: 123_456,
    };
    let mut history = History::default();
    history.start(Some(&dictionary))?;
    let mut seq = [Sequence::new(0, 3, 1); 8];
    seq[7] = Sequence::new(1, 4, 2);
    let mut out = Vec::new();
    history.write(&mut out, &seq, &mut Vec::new(), 4, 128);
    // The terminal unit occupies the last row. A positive unit of the
    // same mass would place it in the regular spread instead.
    let inverse = Inverse::new(&f);
    let mut expected = alloc::vec![8, 0xfc];
    send(&mut expected, &seq, &[&inverse; 3]);
    assert_eq!(out, expected);
    Ok(())
}
