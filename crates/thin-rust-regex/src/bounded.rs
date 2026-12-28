// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Ordered searches and template expansion under a shared caller budget.

use alloc::{collections::TryReserveError, string::String};
use core::{fmt, iter::FusedIterator};

use crate::{CaptureLocations, Captures, Cursor, Match, MatchLimit, MatchLimits, Regex};

impl Regex {
    /// The first leftmost match, charging the search to `limits`.
    ///
    /// # Errors
    /// Returns the first refused request. Admitted work stays charged.
    pub fn try_find<'h>(
        &self,
        input: &'h str,
        limits: &mut MatchLimits,
    ) -> Result<Option<Match<'h>>, MatchLimit> {
        self.try_find_at(input, 0, limits)
    }

    /// As [`try_find`](Self::try_find), starting at byte `from` with the
    /// preceding assertion context. An invalid boundary gives an uncharged miss.
    ///
    /// # Errors
    /// Returns the first refused request. Admitted work stays charged.
    pub fn try_find_at<'h>(
        &self,
        input: &'h str,
        from: usize,
        limits: &mut MatchLimits,
    ) -> Result<Option<Match<'h>>, MatchLimit> {
        self.search(&mut CaptureLocations::default(), input, from, false, limits)
    }

    /// Record the first match's group offsets in reusable storage. Clear
    /// participation on a miss or refusal.
    ///
    /// # Errors
    /// Returns the first refused request, including during replay of wide
    /// captures. Admitted work stays charged.
    pub fn try_captures_read<'h>(
        &self,
        locations: &mut CaptureLocations,
        input: &'h str,
        limits: &mut MatchLimits,
    ) -> Result<Option<Match<'h>>, MatchLimit> {
        self.try_captures_read_at(locations, input, 0, limits)
    }

    /// As [`try_captures_read`](Self::try_captures_read), keeping the context
    /// before byte `from`. An invalid boundary clears participation and gives
    /// an uncharged miss.
    ///
    /// # Errors
    /// Returns the first refused request. Admitted work stays charged.
    pub fn try_captures_read_at<'h>(
        &self,
        locations: &mut CaptureLocations,
        input: &'h str,
        from: usize,
        limits: &mut MatchLimits,
    ) -> Result<Option<Match<'h>>, MatchLimit> {
        self.search(locations, input, from, true, limits)
    }

    /// Walk [`find_iter`](Self::find_iter) in order under one budget.
    /// Yields the first refusal once and ends. Admitted work stays charged.
    pub fn try_find_iter<'h>(
        &self,
        input: &'h str,
        limits: &mut MatchLimits,
    ) -> impl FusedIterator<Item = Result<Match<'h>, MatchLimit>> {
        self.try_iter(input, false, limits)
            .map(|found| found.map(|c| c.whole))
    }

    /// Walk [`captures_iter`](Self::captures_iter) in order under one budget.
    /// Yields the first refusal once and ends. Admitted work stays charged.
    pub fn try_captures_iter<'h>(
        &self,
        input: &'h str,
        limits: &mut MatchLimits,
    ) -> impl FusedIterator<Item = Result<Captures<'h>, MatchLimit>> {
        self.try_iter(input, true, limits)
    }

    fn try_iter<'h>(
        &self,
        input: &'h str,
        capture: bool,
        limits: &mut MatchLimits,
    ) -> impl FusedIterator<Item = Result<Captures<'h>, MatchLimit>> {
        let mut cursor = Cursor::default();
        core::iter::from_fn(move || {
            let next = cursor.next_with(self, input, capture, limits);
            if next.is_err() {
                cursor.position = input.len() + 1;
            }
            next.transpose()
        })
        .fuse()
    }

    /// Append the result of [`replace_all`](Self::replace_all), including the
    /// unchanged input on a miss. `max_bytes` bounds the appended bytes alone.
    ///
    /// # Errors
    /// Returns [`ReplaceError`] if the work budget, byte limit or destination
    /// allocation refuses a request. The original contents remain intact.
    /// The destination can retain added capacity and admitted work stays charged.
    pub fn try_replace_all_into(
        &self,
        input: &str,
        replacement: &str,
        out: &mut String,
        max_bytes: usize,
        limits: &mut MatchLimits,
    ) -> Result<(), ReplaceError> {
        let original = out.len();
        let mut append = |part: &str| {
            let used = out.len() - original;
            let left = max_bytes - used;
            if part.len() > left {
                return Err(ReplaceError::Output {
                    limit: max_bytes,
                    needed: used as u128 + part.len() as u128,
                });
            }
            if part.len() > out.capacity() - out.len() {
                let additional = out.capacity().min(left).max(part.len());
                out.try_reserve_exact(additional)
                    .map_err(|source| ReplaceError::Allocation { additional, source })?;
            }
            out.push_str(part);
            Ok(())
        };
        let mut rewrite = || {
            limits.admit(replacement.len() as u64, 1)?;
            let capture = replacement.contains('$');
            let mut cursor = Cursor::default();
            let mut at = 0;
            while let Some(caps) = cursor.next_with(self, input, capture, limits)? {
                append(&input[at..caps.whole.start])?;
                if capture {
                    limits.admit(replacement.len() as u64, 1)?;
                    caps.expand_with(replacement, limits, &mut append)?;
                } else {
                    append(replacement)?;
                }
                at = caps.whole.end;
                cursor.locations.slots = caps.slots;
            }
            append(&input[at..])
        };
        let result = rewrite();
        if result.is_err() {
            out.truncate(original);
        }
        result
    }
}

/// Failure to append the entire replacement.
#[derive(Debug)]
pub enum ReplaceError {
    /// Search or expansion exceeded the shared budget.
    Match(MatchLimit),
    /// An append would exceed the byte limit.
    Output {
        /// Maximum number of appended bytes.
        limit: usize,
        /// Bytes through the first refused append.
        needed: u128,
    },
    /// The destination could not grow.
    Allocation {
        /// Additional bytes requested beyond the current length.
        additional: usize,
        /// Original reservation failure.
        source: TryReserveError,
    },
}

impl From<MatchLimit> for ReplaceError {
    fn from(error: MatchLimit) -> Self {
        Self::Match(error)
    }
}

impl fmt::Display for ReplaceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Match(error) => error.fmt(f),
            Self::Output { limit, needed } => {
                write!(f, "replacement needs {needed} bytes with {limit} allowed")
            }
            Self::Allocation { additional, .. } => {
                write!(f, "cannot reserve {additional} more bytes for replacement")
            }
        }
    }
}

impl core::error::Error for ReplaceError {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::Match(error) => Some(error),
            Self::Allocation { source, .. } => Some(source),
            Self::Output { .. } => None,
        }
    }
}

impl thin_rust_error::StructuredError for ReplaceError {
    thin_rust_error::error_visit! {
        Match(error) => "regex-replace-match" { "cause" => Cause(error) },
        Output { limit, needed } => "regex-replace-output" {
            "limit" => ByteCount(*limit as u128), "needed" => ByteCount(*needed),
        },
        Allocation { additional, source } => "regex-replace-allocation" {
            "additional" => ByteCount(*additional as u128), "cause" => Code(reservation_code(source)),
        },
    }
}

// TryReserveError exposes no kind on stable Rust. Keep its original type in
// Error::source and the same opaque code on hosts with and without std.
fn reservation_code(_: &TryReserveError) -> &'static str {
    "std-try-reserve"
}
