// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use crate::{
    Error, ErrorKind,
    entropy::{Fse, Huffman, LOG, MAX, Tables, take},
    frame::word,
};
const MAGIC: u32 = 0xec30_a437;
/// Borrowed raw history or a formatted dictionary.
#[derive(Debug, Clone, Copy)]
pub enum Dictionary<'a> {
    /// Prefix bytes without an identifier.
    Raw(&'a [u8]),
    /// An RFC 8878 dictionary with an identifier and entropy tables.
    Formatted(&'a [u8]),
}
/// Ready to share between streams. The original bytes must remain available.
#[derive(Debug, Clone)]
pub struct PreparedDictionary<'a> {
    pub(crate) history: &'a [u8],
    pub(crate) tables: Tables,
    pub(crate) id: u32,
}
impl PreparedDictionary<'_> {
    /// Return zero for raw history.
    #[must_use]
    pub const fn id(&self) -> u32 {
        self.id
    }
}
impl<'a> Dictionary<'a> {
    /// Validate the identifier, entropy tables and initial offsets.
    ///
    /// # Errors
    /// Refuses malformed dictionary headers and invalid offsets.
    pub fn prepare(self) -> Result<PreparedDictionary<'a>, Error> {
        let mut tables = Tables::new();
        let bad = |n| ErrorKind::Dictionary.at(n);
        let bytes = match self {
            Self::Raw(history) if history.len() < 8 => return Err(bad(0)),
            Self::Raw(history) => {
                return Ok(PreparedDictionary {
                    history,
                    tables,
                    id: 0,
                });
            }
            Self::Formatted(bytes) => bytes,
        };
        if bytes.len() < 8 || word(bytes) != MAGIC || word(&bytes[4..]) == 0 {
            return Err(bad(0));
        }
        let id = word(&bytes[4..]);
        let mut src = &bytes[8..];
        tables.huff = Some(Huffman::parse(&mut src).map_err(|_cause| bad(8))?);
        let mut seq = crate::entropy::PREDEFINED.clone();
        for i in [1, 2, 0] {
            let offset = (bytes.len() - src.len()) as u64;
            seq[i] = Fse::from_symbols(
                &Fse::parse(&mut src, MAX[i], LOG[i]).map_err(|_cause| bad(offset))?,
                i,
            );
        }
        tables.seq = Some(seq);
        let offset = (bytes.len() - src.len()) as u64;
        let reps = take(&mut src, 12).map_err(|_cause| bad(offset))?;
        for (dest, bytes) in tables.reps.iter_mut().zip(reps.as_chunks::<4>().0) {
            *dest = word(bytes);
            if *dest == 0 || *dest as usize > src.len() {
                return Err(bad(offset));
            }
        }
        Ok(PreparedDictionary {
            history: src,
            tables,
            id,
        })
    }
}

use crate::{pack, reserve};
use alloc::vec::Vec;

/// Deterministic dictionary creation. The budget includes the formatted header.
#[derive(Debug, Clone, Copy)]
pub struct Trainer {
    /// Nonzero application-assigned dictionary identifier. Use 32768 through 2147483647 for public distribution.
    pub id: u32,
    /// Largest dictionary to return in bytes.
    pub capacity: usize,
}

fn bucket(four: &[u8]) -> usize {
    (word(four).wrapping_mul(0x9e37_79b1) >> 18) as usize
}

impl Trainer {
    fn header(self) -> Result<Vec<u8>, Error> {
        if self.id == 0 || self.capacity < 64 {
            return Err(ErrorKind::Parameter.at(0));
        }
        let mut out = Vec::new();
        reserve(&mut out, 512).map_err(|e| e.at(0))?;
        out.extend_from_slice(&MAGIC.to_le_bytes());
        out.extend_from_slice(&self.id.to_le_bytes());
        // Start with complete alphabets so any sample set admits all symbols.
        if !pack::write_weights(&mut out, &[1; 255]) {
            return Err(ErrorKind::Dictionary.at(0));
        }
        for n in [32, 53, 36] {
            let mut freq = [1; 53];
            freq[..64 - n].fill(2);
            pack::describe(&mut out, 6, &freq[..n]);
        }
        for x in [1u32, 4, 8] {
            out.extend_from_slice(&x.to_le_bytes());
        }
        if self.capacity < out.len() + 9 {
            return Err(ErrorKind::Parameter.at(0));
        }
        Ok(out)
    }
    /// Wrap an exact history in an RFC dictionary. Refuses fewer than nine bytes,
    /// a zero ID, a budget too small for the result or allocation failure.
    ///
    /// # Errors
    /// Refuses invalid settings, insufficient history, exceeded capacity or allocation failure.
    pub fn create(self, history: &[u8]) -> Result<Vec<u8>, Error> {
        let mut out = self.header()?;
        if history.len() < 9 || history.len() > self.capacity - out.len() {
            return Err(ErrorKind::Parameter.at(0));
        }
        reserve(&mut out, history.len()).map_err(|e| e.at(0))?;
        out.extend_from_slice(history);
        Ok(out)
    }
    /// Select recurring four-byte strings in sample order, keeping each selected
    /// region once.
    ///
    /// # Errors
    /// Refuses inadequate samples, invalid settings or allocation failure.
    pub fn train(self, samples: &[&[u8]]) -> Result<Vec<u8>, Error> {
        let mut out = self.header()?;
        let start = out.len();
        let mut scores = Vec::new();
        reserve(&mut scores, 16384).map_err(|e| e.at(0))?;
        scores.resize(16384, 0u32);
        for sample in samples {
            for w in sample.windows(4) {
                let score = &mut scores[bucket(w)];
                *score = score.saturating_add(1);
            }
        }
        let count = samples
            .iter()
            .try_fold(0usize, |n, s| n.checked_add(s.len().div_ceil(64)))
            .ok_or_else(|| ErrorKind::Storage.at(0))?;
        let mut candidates = Vec::new();
        reserve(&mut candidates, count).map_err(|e| e.at(0))?;
        reserve(
            &mut out,
            (self.capacity - start).min(count.saturating_mul(64)),
        )
        .map_err(|e| e.at(0))?;
        for sample in samples {
            for part in sample.chunks(64).filter(|p| p.len() >= 4) {
                let score = part
                    .windows(4)
                    .map(|w| u64::from(scores[bucket(w)]))
                    .sum::<u64>();
                candidates.push((score, candidates.len(), part));
            }
        }
        candidates.sort_unstable_by_key(|&(score, index, _)| (core::cmp::Reverse(score), index));
        for (_, _, part) in candidates {
            let n = part.len().min(self.capacity - out.len());
            if n == 0 {
                break;
            }
            if !part[..n].windows(4).any(|w| scores[bucket(w)] > 0) {
                continue;
            }

            out.extend_from_slice(&part[..n]);
            for w in part[..n].windows(4) {
                scores[bucket(w)] = 0;
            }
        }
        if out.len() - start < 9 {
            return Err(ErrorKind::Dictionary.at(0));
        }
        Ok(out)
    }
}
