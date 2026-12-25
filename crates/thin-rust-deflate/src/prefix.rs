// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The first position at which two byte strings differ.

/// The length of the common prefix of `a` and `b`: the index of the first
/// byte at which they differ, or the shorter length when one is a prefix of
/// the other.
///
/// Word-parallel: both slices are walked in sixteen-byte words, and a word
/// pair is compared as one `u128` XOR. A zero XOR is sixteen shared bytes; the
/// first non-zero XOR ends the prefix, and because the words are read
/// little-endian the first differing byte is the lowest non-zero byte of the
/// XOR, so its offset in the word is the XOR's trailing-zero count over 8. The
/// bytes after the last whole word pair are one more word pair ending at the
/// shorter length, overlapping the one before it; a key shorter than sixteen
/// bytes is two overlapping eight-byte words, and only one shorter than eight
/// is compared one byte at a time. A sixteen-byte step halves the loop's
/// compare-and-branch count against an eight-byte one, and on x86-64 its
/// equality test lowers to one `pcmpeqb`/`pmovmskb` pair, eight instructions
/// per sixteen bytes where two eight-byte steps take fourteen; the overlapping
/// last word replaces the byte-at-a-time tail after the last whole word.
///
/// The encoder finds the length of a match with it. It is `#[inline]`, so a
/// short key, such as a front-coded dictionary record, is compared in its
/// caller's loop with no call. It allocates nothing and never panics.
///
/// ```
/// use thin_rust_deflate::common_prefix_len;
///
/// assert_eq!(common_prefix_len(b"prefix", b"preface"), 4);
/// assert_eq!(common_prefix_len(b"pre", b"prefix"), 3);
/// ```
#[inline]
#[must_use]
pub fn common_prefix_len(a: &[u8], b: &[u8]) -> usize {
    let len = a.len().min(b.len());
    let (a, b) = (&a[..len], &b[..len]);
    let (a_words, _) = a.as_chunks::<16>();
    let (b_words, _) = b.as_chunks::<16>();
    for (k, (x, y)) in a_words.iter().zip(b_words).enumerate() {
        let diff = u128::from_le_bytes(*x) ^ u128::from_le_bytes(*y);
        if diff != 0 {
            return k * 16 + (diff.trailing_zeros() / u8::BITS) as usize;
        }
    }
    let done = a_words.len() * 16;
    if done == len {
        return len;
    }
    // The bytes after the last whole word are the end of one more word ending
    // at `len`, overlapping the one before it: the bytes it shares with the
    // words before it are equal, so its first difference is the first
    // difference. A key shorter than sixteen bytes takes the eight-byte form.
    if let (Some(x), Some(y)) = (a.last_chunk::<16>(), b.last_chunk::<16>()) {
        let diff = u128::from_le_bytes(*x) ^ u128::from_le_bytes(*y);
        return if diff == 0 {
            len
        } else {
            len - 16 + (diff.trailing_zeros() / u8::BITS) as usize
        };
    }
    if let (Some(x), Some(y)) = (a.first_chunk::<8>(), b.first_chunk::<8>()) {
        let diff = u64::from_le_bytes(*x) ^ u64::from_le_bytes(*y);
        if diff != 0 {
            return (diff.trailing_zeros() / u8::BITS) as usize;
        }
    }
    if let (Some(x), Some(y)) = (a.last_chunk::<8>(), b.last_chunk::<8>()) {
        let diff = u64::from_le_bytes(*x) ^ u64::from_le_bytes(*y);
        return if diff == 0 {
            len
        } else {
            len - 8 + (diff.trailing_zeros() / u8::BITS) as usize
        };
    }
    a.iter().zip(b).take_while(|(x, y)| x == y).count()
}

#[cfg(test)]
mod tests {
    use alloc::vec::Vec;

    use super::common_prefix_len;

    /// Every length through three sixteen-byte words, a single difference at
    /// every position (and none), both argument orders and unequal lengths:
    /// the sixteen-byte words, the overlapping last word, the two eight-byte
    /// words of a short key and the byte walk of a shorter one all answer the
    /// first differing index.
    #[test]
    fn every_path_answers_the_first_difference() {
        for len in 0..=48_usize {
            let base: Vec<u8> = (0..=250).cycle().step_by(7).take(len).collect();
            for at in 0..=len {
                let mut other = base.clone();
                if at < len {
                    other[at] ^= 0x5A;
                }
                assert_eq!(common_prefix_len(&base, &other), at, "len {len} at {at}");
                assert_eq!(common_prefix_len(&other, &base), at, "len {len} at {at}");
                let longer = [other.as_slice(), &[1, 2, 3]].concat();
                assert_eq!(common_prefix_len(&base, &longer), at, "len {len} at {at}");
            }
        }
    }
}
