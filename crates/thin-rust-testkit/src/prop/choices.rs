// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The recorded choice sequence every generator draws from, and the in-house
//! pseudo-random stream behind it.
//!
//! A generator never sees a random number generator. It asks a [`Choices`] for
//! a bounded integer (`draw(max)` answers something in `0..=max`), and the
//! answer is appended to a record. In random mode the answer comes from a
//! `xoshiro256**` stream; in replay mode it comes from a stored sequence. Because
//! every value a property sees is a pure function of that record, shrinking
//! edits the record — deletes spans, lowers entries, reorders them — and
//! replays it, and the replayed value is by construction one the generator can
//! produce. That is why shrinking works through `prop_map`, `prop_flat_map`
//! and `prop_filter` alike.

use std::fmt;

use crate::rng::Xoshiro256;

/// Why a generator could not produce a value from the choices it was given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Invalid {
    /// A filter, a size constraint or a transition precondition rejected more
    /// candidates than the run's reject budget allows.
    RejectLimit,
    /// The generator made more draws than one value may take
    /// ([`Choices::MAX_DRAWS`]) — an unbounded recursion or a runaway loop.
    Overrun,
}

impl fmt::Display for Invalid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::RejectLimit => f.write_str("the reject budget is exhausted"),
            Self::Overrun => write!(
                f,
                "generation made more than {} draws for one value",
                Choices::MAX_DRAWS
            ),
        }
    }
}

impl std::error::Error for Invalid {}

/// A malformed hexadecimal choice sequence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HexError(String);

impl fmt::Display for HexError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for HexError {}

/// One recorded draw: the answer and the bound it was drawn under.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Draw {
    pub(crate) value: u64,
    pub(crate) max: u64,
}

#[derive(Debug, Clone)]
enum Source {
    Random(Xoshiro256),
    Values { values: Vec<u64>, next: usize },
    Bytes { bytes: Vec<u8>, next: usize },
}

/// The source every generator draws from, and the record of what it drew.
///
/// * [`Choices::random`] draws from a seeded `xoshiro256**` stream.
/// * [`Choices::from_bytes`] and [`Choices::from_hex`] replay a byte string:
///   a draw bounded by `max` consumes the fewest big-endian bytes that can
///   hold `max` (none when `max` is 0) and answers that number modulo
///   `max + 1`. Any byte string therefore drives any generator, and an
///   exhausted string answers 0 — the simplest choice — from then on.
///
/// [`Choices::to_bytes`] writes the record in exactly that encoding, so
/// `Choices::from_bytes(&choices.to_bytes())` reproduces the value `choices`
/// produced. That is the replayable sequence a failing property prints.
#[derive(Debug, Clone)]
pub struct Choices {
    source: Source,
    record: Vec<Draw>,
    rejects_left: u32,
    reject_reason: Option<String>,
}

/// The reject budget of a replayed sequence: a replay is one value, so this
/// bounds one generation rather than a run.
const REPLAY_REJECTS: u32 = 10_000;

impl Choices {
    /// The most draws one value may take before generation is abandoned as
    /// [`Invalid::Overrun`].
    pub const MAX_DRAWS: usize = 1 << 24;

    /// Draw from the `xoshiro256**` stream seeded with `seed`, with the default
    /// reject budget of [`super::Config`].
    #[must_use]
    pub fn random(seed: u64) -> Self {
        Self::random_with_budget(seed, super::Config::default().max_rejects)
    }

    pub(crate) fn random_with_budget(seed: u64, rejects_left: u32) -> Self {
        Self::with_source(Source::Random(Xoshiro256::from_seed(seed)), rejects_left)
    }

    /// Start the next case, dropping draw storage above the requested budget.
    pub(super) fn restart_random(&mut self, seed: u64, rejects_left: u32, retained: usize) {
        if self.record.capacity() > retained / size_of::<Draw>() {
            self.record = Vec::new();
        } else {
            self.record.clear();
        }
        self.source = Source::Random(Xoshiro256::from_seed(seed));
        self.rejects_left = rejects_left;
        self.reject_reason = None;
    }

    /// Replay `bytes` (see the type's documentation for the encoding).
    #[must_use]
    pub fn from_bytes(bytes: &[u8]) -> Self {
        Self::replay_bytes(bytes.to_vec())
    }

    fn replay_bytes(bytes: Vec<u8>) -> Self {
        Self::with_source(Source::Bytes { bytes, next: 0 }, REPLAY_REJECTS)
    }

    /// Replay a hexadecimal choice sequence, as printed by a failing property.
    /// ASCII whitespace between digits is ignored.
    ///
    /// # Errors
    ///
    /// A character that is not a hexadecimal digit, and an odd number of
    /// digits.
    pub fn from_hex(hex: &str) -> Result<Self, HexError> {
        choice_bytes(hex).map(Self::replay_bytes)
    }

    pub(super) fn replay_values(values: Vec<u64>) -> Self {
        Self::with_source(Source::Values { values, next: 0 }, REPLAY_REJECTS)
    }

    /// Reuse the candidate and record, resetting both budgets even after a panic.
    pub(super) fn edit_replay(&mut self, best: &[u64], edit: impl FnOnce(&mut Vec<u64>)) {
        if let Source::Values { values, next } = &mut self.source {
            values.clear();
            values.extend_from_slice(best);
            edit(values);
            *next = 0;
            self.record.clear();
            self.rejects_left = REPLAY_REJECTS;
            self.reject_reason = None;
        } else {
            // A custom strategy has mutable access and can replace the source.
            let mut candidate = best.to_vec();
            edit(&mut candidate);
            *self = Self::replay_values(candidate);
        }
    }

    const fn with_source(source: Source, rejects_left: u32) -> Self {
        Self {
            source,
            record: Vec::new(),
            rejects_left,
            reject_reason: None,
        }
    }

    /// Whether the choices come from the random stream rather than a replay.
    #[must_use]
    pub const fn is_random(&self) -> bool {
        matches!(self.source, Source::Random(_))
    }

    /// A choice in `0..=max`, recorded. Shrinking lowers recorded choices
    /// towards 0, so a generator should map 0 to its simplest value.
    ///
    /// # Errors
    ///
    /// [`Invalid::Overrun`] beyond [`Self::MAX_DRAWS`] choices.
    pub fn draw(&mut self, max: u64) -> Result<u64, Invalid> {
        self.draw_with(max, |rng| rng.up_to(max))
    }

    /// A choice in `0..=max` whose random-mode answer is `pick`'s rather than a
    /// uniform one. Replays read it like any other draw. This is how weighted
    /// and target-sized choices keep their distribution while staying
    /// shrinkable.
    fn draw_with(
        &mut self,
        max: u64,
        pick: impl FnOnce(&mut Xoshiro256) -> u64,
    ) -> Result<u64, Invalid> {
        if self.record.len() >= Self::MAX_DRAWS {
            return Err(Invalid::Overrun);
        }
        let value = match &mut self.source {
            Source::Random(rng) => pick(rng),
            Source::Values { values, next } => {
                let raw = values.get(*next).copied().unwrap_or(0);
                *next += 1;
                reduce(raw, max)
            }
            Source::Bytes { bytes, next } => {
                let mut raw = 0u64;
                for _ in 0..byte_width(max) {
                    raw = (raw << 8) | u64::from(bytes.get(*next).copied().unwrap_or(0));
                    *next += 1;
                }
                reduce(raw, max)
            }
        };
        debug_assert!(value <= max, "a pick of {value} is above {max}");
        self.record.push(Draw { value, max });
        Ok(value)
    }

    /// A boolean that is `true` with probability `p` in random mode.
    ///
    /// # Errors
    ///
    /// Those of [`Self::draw`].
    pub fn weighted_bool(&mut self, p: f64) -> Result<bool, Invalid> {
        Ok(self.draw_with(1, |rng| u64::from(rng.unit() < p))? == 1)
    }

    /// A boolean whose random-mode answer is `wanted`: a size-driving
    /// continuation flag that a replay may turn off.
    pub(crate) fn forced_bool(&mut self, wanted: bool) -> Result<bool, Invalid> {
        Ok(self.draw_with(1, |_| u64::from(wanted))? == 1)
    }

    /// An index into `weights`, chosen in proportion to them. Shrinking lowers
    /// the ticket, so the first positive-weight alternative is the target.
    ///
    /// # Panics
    ///
    /// When `weights` is empty or their sum is zero.
    ///
    /// # Errors
    ///
    /// Those of [`Self::draw`].
    pub fn weighted_index(&mut self, weights: &[u32]) -> Result<usize, Invalid> {
        assert!(
            !weights.is_empty(),
            "a weighted choice needs an alternative"
        );
        let total: u64 = weights.iter().map(|&weight| u64::from(weight)).sum();
        assert!(total > 0, "a weighted choice needs a positive total weight");
        let mut ticket = self.draw(total - 1)?;
        for (index, &weight) in weights.iter().enumerate() {
            let weight = u64::from(weight);
            if ticket < weight {
                return Ok(index);
            }
            ticket -= weight;
        }
        unreachable!("the ticket is below the total weight")
    }

    /// A random-mode target size in `min..=max`, not recorded: a replay's
    /// size is decided by its continuation flags alone.
    pub(crate) fn target_size(&mut self, min: usize, max: usize) -> usize {
        match &mut self.source {
            #[expect(
                clippy::cast_possible_truncation,
                reason = "the draw is at most max - min, which is a usize"
            )]
            Source::Random(rng) => min + rng.up_to((max - min) as u64) as usize,
            Source::Values { .. } | Source::Bytes { .. } => max,
        }
    }

    /// Charge one rejected candidate — a filter miss, an unmet size, a failed
    /// precondition — against the reject budget. `reason` names the rejecter
    /// in the error when the budget runs out.
    ///
    /// # Errors
    ///
    /// [`Invalid::RejectLimit`] when no reject is left.
    pub fn reject(&mut self, reason: &str) -> Result<(), Invalid> {
        if self.rejects_left == 0 {
            self.reject_reason = Some(reason.to_owned());
            return Err(Invalid::RejectLimit);
        }
        self.rejects_left -= 1;
        Ok(())
    }

    pub(crate) const fn rejects_left(&self) -> u32 {
        self.rejects_left
    }

    pub(crate) fn take_reject_reason(&mut self) -> Option<String> {
        self.reject_reason.take()
    }

    /// How many choices have been drawn.
    #[must_use]
    pub fn len(&self) -> usize {
        self.record.len()
    }

    /// Whether nothing has been drawn.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.record.is_empty()
    }

    pub(super) fn values(&self) -> impl ExactSizeIterator<Item = u64> + '_ {
        self.record.iter().map(|draw| draw.value)
    }

    fn encoded_len(&self) -> usize {
        self.record.iter().map(|draw| byte_width(draw.max)).sum()
    }

    fn encode(&self, mut write: impl FnMut(&[u8])) {
        for draw in &self.record {
            let width = byte_width(draw.max);
            write(&draw.value.to_be_bytes()[8 - width..]);
        }
    }

    /// The record in the byte encoding [`Choices::from_bytes`] replays.
    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        self.write_bytes(&mut bytes);
        bytes
    }

    /// Append replay bytes to caller-supplied storage.
    ///
    /// # Panics
    ///
    /// If the resulting length exceeds `isize::MAX`.
    pub fn write_bytes(&self, bytes: &mut Vec<u8>) {
        bytes.reserve_exact(self.encoded_len());
        self.encode(|part| bytes.extend_from_slice(part));
    }

    /// The record as lowercase hexadecimal, the form a failing property
    /// prints and [`Choices::from_hex`] reads.
    #[must_use]
    pub fn to_hex(&self) -> String {
        let mut out = String::new();
        self.write_hex(&mut out);
        out
    }

    /// Appends the lowercase digits of [`Self::to_hex`] to `out`.
    ///
    /// # Panics
    ///
    /// If the resulting string exceeds [`isize::MAX`] bytes.
    pub fn write_hex(&self, out: &mut String) {
        out.reserve(2 * self.encoded_len());
        self.encode(|part| thin_rust_hex::encode_into(part, out));
    }
}

/// The bytes a draw bounded by `max` consumes: the fewest that hold `max`.
const fn byte_width(max: u64) -> usize {
    (64 - max.leading_zeros() as usize).div_ceil(8)
}

const fn reduce(raw: u64, max: u64) -> u64 {
    if max == u64::MAX {
        raw
    } else {
        raw % (max + 1)
    }
}

/// The choice sequence `hex` spells, spaces, tabs and line breaks between
/// digits ignored, read by [`thin_rust_hex::decode`] and refused in this
/// module's words.
fn choice_bytes(hex: &str) -> Result<Vec<u8>, HexError> {
    let whitespace = |character| matches!(character, ' ' | '\t' | '\n' | '\r');
    let filtered;
    let digits = if hex.contains(whitespace) {
        filtered = hex.chars().filter(|&c| !whitespace(c)).collect::<String>();
        filtered.as_str()
    } else {
        hex
    };
    thin_rust_hex::decode(digits).map_err(|error| match error {
        thin_rust_hex::HexError::InvalidDigit { byte, .. } => HexError(format!(
            "`{}` is not a hexadecimal digit",
            char::from(byte).escape_default()
        )),
        _ => HexError(format!(
            "a choice sequence has an even number of hex digits, not {}",
            digits.len()
        )),
    })
}

#[cfg(test)]
mod tests {
    use super::{byte_width, choice_bytes};

    #[test]
    fn byte_width_is_the_fewest_bytes_holding_the_bound() {
        assert_eq!(byte_width(0), 0);
        assert_eq!(byte_width(1), 1);
        assert_eq!(byte_width(255), 1);
        assert_eq!(byte_width(256), 2);
        assert_eq!(byte_width(u64::MAX), 8);
    }

    #[test]
    fn hex_round_trips_and_refuses_what_is_not_hex() {
        assert_eq!(choice_bytes("00ab7f"), Ok(vec![0x00, 0xab, 0x7f]));
        assert_eq!(choice_bytes("00 AB\n7f"), Ok(vec![0x00, 0xab, 0x7f]));
        assert!(choice_bytes("0").is_err());
        assert!(choice_bytes("0g").is_err());
        assert_eq!(choice_bytes(""), Ok(Vec::new()));
    }
}
