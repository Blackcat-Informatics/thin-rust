// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The match copy of the decoder.

/// Bytes a match copy may write past the end of the match. The decoder keeps
/// this much writable room after every position it copies to.
pub(crate) const COPY_SLACK: usize = 32;

/// Copies `N` bytes from `from` to `to`, read before they are written.
#[inline(always)]
fn chunk<const N: usize>(buf: &mut [u8], from: usize, to: usize) {
    let bytes = *buf[from..].first_chunk::<N>().unwrap_or(&[0; N]);
    if let Some(out) = buf[to..].first_chunk_mut::<N>() {
        *out = bytes;
    }
}

/// Copies `len` bytes to `buf[at..]` from `dist` bytes earlier, byte by byte
/// in effect: a distance shorter than the length repeats the last `dist`
/// bytes. May overwrite `buf[at + len..at + len + COPY_SLACK]`.
///
/// Whole chunks are copied, so the slack takes what the last one writes past
/// the match. A distance below a chunk is widened first: each step doubles the
/// length of the repeated part until a chunk no longer overlaps its source.
///
/// # Panics
///
/// When `dist` is 0 or exceeds `at`, or `buf` lacks the slack.
#[inline(always)]
pub(crate) fn copy_match(buf: &mut [u8], at: usize, dist: usize, len: usize) {
    assert!(dist >= 1 && dist <= at, "match copy before the window");
    // Everything below is relative to the first byte read.
    let buf = &mut buf[at - dist..at + len + COPY_SLACK];
    let end = dist + len;
    if dist >= 32 {
        let mut done = 0;
        while done < len {
            chunk::<32>(buf, done, done + dist);
            done += 32;
        }
        return;
    }
    // `buf[..filled]` is final and repeats with period `period`.
    let (mut period, mut filled) = (dist, dist);
    while period < 16 {
        chunk::<16>(buf, 0, period);
        filled = 2 * period;
        period = filled;
    }
    while filled < end {
        chunk::<16>(buf, filled - period, filled);
        filled += 16;
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec::Vec;

    use super::{COPY_SLACK, copy_match};

    /// Every distance around the chunk sizes with every match length, against
    /// the copy of one byte after the other. Bytes before the match and beyond
    /// the slack stay as they were.
    #[test]
    fn a_match_copy_repeats_the_bytes_before_it() {
        const BEFORE: usize = 80;
        for dist in 1..=70 {
            for len in 1..=258 {
                let mut found: Vec<u8> = (0..=250)
                    .cycle()
                    .step_by(7)
                    .take(BEFORE + len + COPY_SLACK + 1)
                    .collect();
                let mut expected = found.clone();
                for at in BEFORE..BEFORE + len {
                    expected[at] = expected[at - dist];
                }
                copy_match(&mut found, BEFORE, dist, len);
                assert_eq!(found[..BEFORE + len], expected[..BEFORE + len]);
                assert_eq!(found.last(), expected.last(), "dist {dist} len {len}");
            }
        }
    }
}
