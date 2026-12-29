// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The open containers of a document. The reader and the writer share it, so
//! that both apply the same rules to depth, completion and map keys.

use crate::{Error, Kind, refuse};
use alloc::vec::Vec;
use core::cmp::Ordering;

/// The effect of one token on the open containers.
#[derive(Clone, Copy)]
pub(crate) enum Shape {
    /// An item without items of its own.
    Scalar,
    /// The item that the tag encloses follows.
    Tag,
    /// An array of items or a map of pairs, with their number if stated.
    Open { map: bool, length: Option<u64> },
    /// The end of a container of indefinite length.
    End,
}

#[derive(Debug)]
struct Frame {
    map: bool,
    /// The key of the current pair is complete.
    keyed: bool,
    /// Items or pairs still to complete. Never zero while the frame is open.
    left: Option<u64>,
    /// Where the current key starts.
    key: usize,
    /// The bytes of the key before it.
    previous: Option<(usize, usize)>,
}

#[derive(Debug)]
pub(crate) struct Nesting {
    frames: Vec<Frame>,
    limit: usize,
    /// Refuse map keys that do not ascend.
    ordered: bool,
    /// The last token was a tag.
    tagged: bool,
    complete: bool,
}

impl Nesting {
    pub(crate) const fn new(limit: usize, ordered: bool) -> Self {
        Self {
            frames: Vec::new(),
            limit,
            ordered,
            tagged: false,
            complete: false,
        }
    }

    /// The document has its one item.
    pub(crate) const fn is_complete(&self) -> bool {
        self.complete
    }

    /// Take the token from `start` to the end of `encoded`, which holds the
    /// document up to and including it.
    pub(crate) fn accept(
        &mut self,
        shape: Shape,
        encoded: &[u8],
        start: usize,
    ) -> Result<(), Error> {
        if let Shape::Scalar = shape {
            return self.scalar(encoded, start);
        }
        let tagged = core::mem::take(&mut self.tagged);
        if let Shape::End = shape {
            let ends = |frame: &Frame| frame.left.is_none() && !frame.keyed;
            if tagged || !self.frames.last().is_some_and(ends) {
                return refuse(Kind::Break, start);
            }
            self.frames.pop();
            return self.finish_item(encoded);
        }
        self.begin(tagged, start);
        match shape {
            Shape::Tag => {
                self.tagged = true;
                return Ok(());
            }
            Shape::Open { map, length } => {
                if self.frames.len() >= self.limit {
                    return refuse(Kind::Depth, start);
                }
                if length != Some(0) {
                    return self.open(map, length, start);
                }
            }
            Shape::Scalar | Shape::End => {}
        }
        self.finish_item(encoded)
    }

    /// Take an item without items of its own, from `start` to the end of
    /// `encoded`.
    #[inline]
    pub(crate) fn scalar(&mut self, encoded: &[u8], start: usize) -> Result<(), Error> {
        let tagged = core::mem::take(&mut self.tagged);
        // An array item with others after it is no key and ends nothing.
        if let Some(Frame {
            map: false,
            left: Some(left),
            ..
        }) = self.frames.last_mut()
            && *left > 1
        {
            *left -= 1;
            return Ok(());
        }
        self.begin(tagged, start);
        self.finish_item(encoded)
    }

    /// Note where a map key starts. A tag before the item is part of the key.
    #[inline]
    fn begin(&mut self, tagged: bool, start: usize) {
        if let Some(frame) = self.frames.last_mut()
            && !tagged
            && !frame.keyed
        {
            frame.key = start;
        }
    }

    fn open(&mut self, map: bool, left: Option<u64>, start: usize) -> Result<(), Error> {
        if self.frames.try_reserve(1).is_err() {
            return refuse(Kind::Allocation, start);
        }
        self.frames.push(Frame {
            map,
            keyed: false,
            left,
            key: 0,
            previous: None,
        });
        Ok(())
    }

    /// Complete the item that ends `encoded`, and each container that it ends.
    fn finish_item(&mut self, encoded: &[u8]) -> Result<(), Error> {
        while let Some(frame) = self.frames.last_mut() {
            if frame.map && !frame.keyed {
                if let Some((from, to)) = frame.previous
                    && self.ordered
                {
                    match encoded[from..to].cmp(&encoded[frame.key..]) {
                        Ordering::Less => {}
                        Ordering::Equal => return refuse(Kind::DuplicateKey, frame.key),
                        Ordering::Greater => return refuse(Kind::KeyOrder, frame.key),
                    }
                }
                frame.previous = Some((frame.key, encoded.len()));
                frame.keyed = true;
                return Ok(());
            }
            frame.keyed = false;
            let Some(left) = &mut frame.left else {
                return Ok(());
            };
            *left -= 1;
            if *left > 0 {
                return Ok(());
            }
            self.frames.pop();
        }
        self.complete = true;
        Ok(())
    }
}
