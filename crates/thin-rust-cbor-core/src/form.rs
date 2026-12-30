// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The deterministic encoding of an item, built from its events.
//!
//! Heads are the shortest, lengths are definite, tags 2 and 3 are reduced and
//! the pairs of a map are sorted when it closes. An indefinite item holds one
//! byte for its head until its length is known. The caller supplies events in
//! a valid order.

use crate::{Kind, Storage, storage::Buffer};
use core::mem;

use crate::{
    Event, Width,
    head::{Head, encode, size},
    track::{Frame, Shape},
};

/// Append bytes, reporting a refusal by the allocator.
pub(crate) fn append(out: &mut impl Buffer<u8>, bytes: &[u8]) -> Result<(), Kind> {
    out.try_reserve(bytes.len())?;
    out.extend_from_slice(bytes);
    Ok(())
}

/// Append a head and its content, which is empty for all but a string. The
/// allocator is asked once for both.
#[inline]
pub(crate) fn append_item(
    out: &mut impl Buffer<u8>,
    head: Head,
    content: &[u8],
) -> Result<(), Kind> {
    let len = head.len();
    out.try_reserve(len + content.len())?;
    let (first, last) = head.bytes();
    out.extend_from_slice(&first[..len.min(first.len())]);
    if len > first.len() {
        out.push(last);
    }
    if !content.is_empty() {
        out.extend_from_slice(content);
    }
    Ok(())
}

/// Append one element, reporting a refusal by the allocator.
#[inline]
pub(crate) fn push<T: Copy>(items: &mut impl Buffer<T>, item: T) -> Result<(), Kind> {
    items.try_reserve(1)?;
    items.push(item);
    Ok(())
}

/// The content of tag 2 or 3 so far, without leading zeros. It enters the
/// output once it exceeds the eight bytes that `value` holds.
#[derive(Clone, Copy, Debug, Default)]
struct Big {
    major: u8,
    digits: u64,
    value: u64,
    start: usize,
}

impl Big {
    /// Take more content. Give the part of it that is significant.
    fn add<'a>(&mut self, bytes: &'a [u8]) -> &'a [u8] {
        let zeros = if self.digits == 0 {
            bytes.iter().take_while(|byte| **byte == 0).count()
        } else {
            0
        };
        let digits = &bytes[zeros..];
        self.digits += digits.len() as u64;
        if self.digits <= 8 {
            for digit in digits {
                self.value = self.value << 8 | u64::from(*digit);
            }
        }
        digits
    }

    /// Bytes of the preferred encoding of the value.
    fn size(self) -> u64 {
        if self.digits <= 8 {
            size(self.value)
        } else {
            1 + size(self.digits) + self.digits
        }
    }
}

/// The string that is open, if any.
#[derive(Clone, Copy, Debug, Default)]
enum Piece {
    #[default]
    None,
    Plain {
        major: u8,
        start: usize,
        len: u64,
    },
    Big(Big),
}

/// An open array or map.
#[derive(Clone, Copy, Debug, Default)]
struct Open {
    run: Run,
    start: usize,
    /// First of its pairs.
    pairs: usize,
    /// Start of the key that is being written.
    key: usize,
}

/// A pair of an open map. It ends where the next one or the map ends.
#[derive(Clone, Copy, Debug, Default)]
struct Pair {
    start: usize,
    key_end: usize,
}

/// A pair by its place among the pairs of its map, and the bytes of its key
/// that decide most comparisons.
#[derive(Clone, Copy, Debug, Default)]
struct Rank {
    lead: u64,
    at: usize,
}

#[derive(Debug, Default)]
pub(crate) struct Form<S: Storage> {
    piece: Piece,
    open: S::Frames<Open, 3>,
    pairs: S::Keys<Pair, 4>,
    ranks: S::Keys<Rank, 0>,
    spare_ranks: S::Keys<Rank, 0>,
    spare_bytes: S::Bytes,
}

impl<S: Storage> Form<S> {
    /// Bytes by which the event lengthens the encoding, with every open item
    /// closed as it stands. Growth of the head of an enclosing array or map is
    /// not part of it.
    ///
    /// `preferred` is the length of the preferred encoding of the event, which
    /// counts where no open string or number changes it.
    #[inline]
    pub(crate) fn cost(&self, event: &Event<'_>, preferred: u64) -> u64 {
        match (event, self.piece) {
            (Event::Bytes(bytes), Piece::Big(big)) => {
                let mut longer = big;
                longer.add(bytes);
                longer.size() - big.size()
            }
            (Event::Bytes(_) | Event::Text(_), Piece::Plain { len, .. }) => {
                let more = content(event).len() as u64;
                more + size(len + more) - size(len)
            }
            (Event::BeginBytes, Piece::Big(_)) | (Event::End, _) => 0,
            (Event::Tag(2 | 3), _) => 1,
            _ => preferred,
        }
    }

    /// Write one event. `top` is the innermost open array, map or tag before
    /// the event, and `chunk` tells that an indefinite string is open.
    /// `encoded` is the preferred head and content of the event where the
    /// caller has them. `ascending` tells that the pairs of the innermost map
    /// are known to be in order.
    pub(crate) fn push(
        &mut self,
        out: &mut impl Buffer<u8>,
        event: &Event<'_>,
        top: Option<Frame>,
        chunk: bool,
        encoded: Option<(Head, &[u8])>,
        ascending: bool,
    ) -> Result<(), Kind> {
        match (event, self.piece) {
            (Event::Bytes(bytes), Piece::Big(big)) => {
                self.extend_big(out, big, bytes)?;
                if !chunk {
                    self.close_string(out)?;
                }
            }
            (Event::Bytes(_) | Event::Text(_), Piece::Plain { major, start, len }) => {
                let bytes = content(event);
                append(out, bytes)?;
                let len = len + bytes.len() as u64;
                self.piece = Piece::Plain { major, start, len };
            }
            (Event::End, Piece::Plain { .. } | Piece::Big(_)) => self.close_string(out)?,
            (Event::BeginBytes, Piece::Big(_)) => {}
            (Event::BeginBytes | Event::BeginText, _) => {
                let major = if matches!(event, Event::BeginBytes) {
                    2
                } else {
                    3
                };
                self.piece = Piece::Plain {
                    major,
                    start: out.len(),
                    len: 0,
                };
                push(out, major << 5)?;
            }
            (Event::Tag(number @ (2 | 3)), _) => {
                self.piece = Piece::Big(Big {
                    major: u8::from(*number == 3),
                    digits: 0,
                    value: 0,
                    start: out.len(),
                });
            }
            (Event::BeginArray(count) | Event::BeginMap(count), _) => {
                self.open(out.len(), 0)?;
                let major = if matches!(event, Event::BeginArray(_)) {
                    4
                } else {
                    5
                };
                append_item(out, Head::new(major, count.unwrap_or(0)), &[])?;
            }
            (Event::End, Piece::None) => {
                if let (Some(open), Some(frame)) = (self.open.pop(), top) {
                    self.close(out, open, frame, ascending)?;
                }
            }
            _ => {
                if let Some((head, content)) = encoded {
                    append_item(out, head, content)?;
                } else if let Some((head, content)) = encode(event, Width::Preferred) {
                    append_item(out, head, content)?;
                }
            }
        }
        Ok(())
    }

    /// State where an array or a map begins and where its key in progress does.
    pub(crate) fn open(&mut self, start: usize, key: usize) -> Result<(), Kind> {
        let open = Open {
            run: Run::default(),
            start,
            pairs: self.pairs.len(),
            key,
        };
        push(&mut self.open, open)
    }

    /// State where a key of the innermost map begins.
    pub(crate) fn begin_key(&mut self, at: usize) {
        if let Some(open) = self.open.last_mut() {
            open.key = at;
        }
    }

    /// State where the key that was begun last ends.
    pub(crate) fn end_key(&mut self, at: usize) -> Result<(), Kind> {
        let Some(open) = self.open.last() else {
            return Ok(());
        };
        let start = open.key;
        self.whole_key(start, at)
    }

    /// State where a whole key of the innermost map stands.
    #[inline]
    pub(crate) fn whole_key(&mut self, start: usize, key_end: usize) -> Result<(), Kind> {
        if let Some(open) = self.open.last_mut()
            && self.pairs.len() == open.pairs
        {
            if open.run.accept(start, key_end) {
                return Ok(());
            }
            open.run.pairs(&mut self.pairs)?;
        }
        push(&mut self.pairs, Pair { start, key_end })
    }

    fn extend_big(
        &mut self,
        out: &mut impl Buffer<u8>,
        mut big: Big,
        bytes: &[u8],
    ) -> Result<(), Kind> {
        let (held, held_value) = (big.digits, big.value);
        let digits = big.add(bytes);
        if big.digits > 8 {
            if held <= 8 {
                // The tag, one byte for the head of its content and the
                // content that the value holds.
                append(out, &[0xc2 | big.major, 0x40])?;
                let empty = (held_value.leading_zeros() / 8) as usize;
                append(out, &held_value.to_be_bytes()[empty..])?;
            }
            append(out, digits)?;
        }
        self.piece = Piece::Big(big);
        Ok(())
    }

    fn close_string(&mut self, out: &mut impl Buffer<u8>) -> Result<(), Kind> {
        match mem::take(&mut self.piece) {
            Piece::None => Ok(()),
            Piece::Plain { major, start, len } => patch(out, start, major, len),
            Piece::Big(big) if big.digits <= 8 => {
                append_item(out, Head::new(big.major, big.value), &[])
            }
            Piece::Big(big) => patch(out, big.start + 1, 2, big.digits),
        }
    }

    fn close(
        &mut self,
        out: &mut impl Buffer<u8>,
        mut open: Open,
        frame: Frame,
        ascending: bool,
    ) -> Result<(), Kind> {
        let map = frame.shape == Shape::Map;
        if map {
            if !ascending {
                open.run.pairs(&mut self.pairs)?;
                self.sort(out, open.pairs)?;
            }
            self.pairs.truncate(open.pairs);
        }
        if frame.definite {
            return Ok(());
        }
        patch(out, open.start, if map { 5 } else { 4 }, frame.count)
    }

    /// Order the pairs from `first` on, which end the output, by their keys.
    fn sort(&mut self, out: &mut [u8], first: usize) -> Result<(), Kind> {
        let pairs = &self.pairs[first..];
        let key = |at: usize| &out[pairs[at].start..pairs[at].key_end];
        if (1..pairs.len()).all(|at| key(at - 1) <= key(at)) {
            return Ok(());
        }
        // Few comparisons read a key again: the eight bytes after the prefix
        // that all keys share come first. No key begins another, so the zeros
        // after a short key do not change the order.
        let mut shared = key(0);
        for at in 1..pairs.len() {
            let same = common(shared, key(at));
            shared = &shared[..same];
        }
        let shared = shared.len();
        self.ranks.clear();
        self.ranks.try_reserve(pairs.len())?;
        for at in 0..pairs.len() {
            self.ranks.push(Rank {
                lead: lead(&key(at)[shared..]),
                at,
            });
        }
        self.ranks.sort_unstable_by_key(|rank| rank.lead);
        for equal in self.ranks.chunk_by_mut(|a, b| a.lead == b.lead) {
            if equal.len() > 1 {
                merge_sort(equal, &mut self.spare_ranks, |a, b| {
                    key(a.at)[shared..] <= key(b.at)[shared..]
                })?;
            }
        }
        let base = pairs[0].start;
        let sorted = &mut self.spare_bytes;
        sorted.clear();
        sorted.try_reserve(out.len() - base)?;
        for rank in self.ranks.iter() {
            let end = pairs.get(rank.at + 1).map_or(out.len(), |next| next.start);
            sorted.extend_from_slice(&out[pairs[rank.at].start..end]);
        }
        out[base..].copy_from_slice(sorted);
        Ok(())
    }
}

/// Bytes that two keys share at their start.
pub(crate) fn common(a: &[u8], b: &[u8]) -> usize {
    let (words, _) = a.as_chunks::<8>();
    let (others, _) = b.as_chunks::<8>();
    let same = words.iter().zip(others).take_while(|(a, b)| a == b).count() * 8;
    let rest = a[same..].iter().zip(&b[same..]);
    same + rest.take_while(|(a, b)| a == b).count()
}

/// The first eight bytes as a number, with zeros after the end.
#[inline]
pub(crate) fn lead(bytes: &[u8]) -> u64 {
    if let Some(first) = bytes.first_chunk() {
        return u64::from_be_bytes(*first);
    }
    let mut first = [0; 8];
    first[..bytes.len()].copy_from_slice(bytes);
    u64::from_be_bytes(first)
}

fn content<'a>(event: &Event<'a>) -> &'a [u8] {
    match *event {
        Event::Bytes(bytes) => bytes,
        Event::Text(text) => text.as_bytes(),
        _ => &[],
    }
}

/// Replace the byte held at `at` by the head for the content that follows it.
fn patch(out: &mut impl Buffer<u8>, at: usize, major: u8, argument: u64) -> Result<(), Kind> {
    let head = Head::new(major, argument);
    let (from, more) = (out.len(), head.len() - 1);
    if more > 0 {
        out.try_reserve(more)?;
        out.resize(from + more, 0);
        out.copy_within(at + 1..from, at + head.len());
    }
    let (first, last) = head.bytes();
    let short = head.len().min(first.len());
    out[at..at + short].copy_from_slice(&first[..short]);
    if head.len() > first.len() {
        out[at + first.len()] = last;
    }
    Ok(())
}

/// Sort without recursion. Each comparison costs at most the length of the key
/// that it places, so a round costs at most the length of all keys: long common
/// prefixes and keys of unequal length cannot raise that.
fn merge_sort<T: Copy>(
    items: &mut [T],
    spare: &mut impl Buffer<T>,
    ordered: impl Fn(&T, &T) -> bool,
) -> Result<(), Kind> {
    spare.clear();
    spare.try_reserve(items.len())?;
    let mut width = 1;
    while width < items.len() {
        for run in items.chunks(2 * width) {
            let (mut left, mut right) = run.split_at(width.min(run.len()));
            while let ([a, left_rest @ ..], [b, right_rest @ ..]) = (left, right) {
                if ordered(a, b) {
                    spare.push(*a);
                    left = left_rest;
                } else {
                    spare.push(*b);
                    right = right_rest;
                }
            }
            spare.extend_from_slice(left);
            spare.extend_from_slice(right);
        }
        items.copy_from_slice(spare);
        spare.clear();
        width *= 2;
    }
    Ok(())
}

impl<S: Storage> Form<S> {
    pub(crate) fn prepare(&mut self, w: crate::Workspace) -> Result<(), Kind> {
        self.open.try_reserve(w.depth)?;
        self.pairs.try_reserve(w.keys)?;
        self.ranks.try_reserve(w.keys)?;
        self.spare_ranks.try_reserve(w.keys)?;
        self.spare_bytes.try_reserve(w.sorting)
    }
    pub(crate) fn reset(&mut self) {
        self.piece = Piece::None;
        self.open.clear();
        self.pairs.clear();
        self.ranks.clear();
        self.spare_ranks.clear();
        self.spare_bytes.clear();
    }
    pub(crate) fn bytes(&self) -> usize {
        self.open.heap_bytes()
            + self.pairs.heap_bytes()
            + self.ranks.heap_bytes()
            + self.spare_ranks.heap_bytes()
            + self.spare_bytes.heap_bytes()
    }
}

/// Equal-width keys at a constant spacing need only four words. Recreate
/// their exact ranges if a later pair needs an index or a sort.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Run {
    start: usize,
    width: usize,
    stride: usize,
    count: usize,
}
impl Run {
    pub(crate) fn previous(self) -> Option<(usize, usize)> {
        let at = self.count.checked_sub(1)?;
        let start = self.start + at * self.stride;
        Some((start, start + self.width))
    }
    pub(crate) fn accept(&mut self, start: usize, end: usize) -> bool {
        let width = end - start;
        if self.count == 0 {
            self.start = start;
            self.width = width;
        } else {
            if width != self.width {
                return false;
            }
            let Some(distance) = start.checked_sub(self.start) else {
                return false;
            };
            if self.count == 1 {
                self.stride = distance;
            } else if self.stride.checked_mul(self.count) != Some(distance) {
                return false;
            }
        }
        self.count += 1;
        true
    }
    pub(crate) fn expand<T: Copy>(
        &mut self,
        items: &mut impl Buffer<T>,
        make: impl Fn(usize, usize) -> T,
    ) -> Result<(), Kind> {
        if self.count == 0 {
            return Ok(());
        }
        items.try_reserve(self.count)?;
        for index in 0..self.count {
            let start = self.start + index * self.stride;
            items.push(make(start, start + self.width));
        }
        self.count = 0;
        Ok(())
    }
    fn pairs(&mut self, items: &mut impl Buffer<Pair>) -> Result<(), Kind> {
        self.expand(items, |start, key_end| Pair { start, key_end })
    }
}
