// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Emphasis matching.
//!
//! Closers are served from left to right (rule 15), each by the nearest
//! opener it may pair with (rule 16). Whether two runs may pair depends on the
//! opener only through its character, whether it can also close, and its
//! length modulo 3. One stack per such combination therefore finds the nearest
//! opener by looking at stack tops, with no search.

use alloc::vec::Vec;

use super::brackets::Link;
use super::{Class, Error, Item, Kind, Span};

/// Two characters, two closing abilities, three residues.
const STACKS: usize = 12;

#[derive(Clone, Copy)]
struct Delimiter {
    underscore: bool,
    residue: usize,
    can_open: bool,
    can_close: bool,
}

impl Delimiter {
    fn new(ch: u8, len: usize, before: Class, after: Class) -> Self {
        use Class::{Other, Punctuation, Whitespace};

        let left = after != Whitespace && (after != Punctuation || before != Other);
        let right = before != Whitespace && (before != Punctuation || after != Other);
        let underscore = ch == b'_';
        let (can_open, can_close) = if underscore {
            (
                left && (!right || before == Punctuation),
                right && (!left || after == Punctuation),
            )
        } else {
            (left, right)
        };
        Self {
            underscore,
            residue: len % 3,
            can_open,
            can_close,
        }
    }

    fn stack(self) -> usize {
        usize::from(self.underscore) * 6 + usize::from(self.can_close) * 3 + self.residue
    }

    /// Whether this closer may pair with an opener in `stack`: the same
    /// character, and the multiple-of-3 condition of rules 9 and 10.
    fn accepts(self, stack: usize) -> bool {
        let underscore = stack >= 6;
        let opener_closes = stack % 6 >= 3;
        let residue = stack % 3;
        let either_both = opener_closes || self.can_open;
        underscore == self.underscore
            && !(either_both
                && (residue + self.residue) % 3 == 0
                && !(residue == 0 && self.residue == 0))
    }
}

#[derive(Clone, Copy, Debug)]
struct Opener {
    item: usize,
    remaining: usize,
}

/// The storage of [`spans`], which one call leaves to the next.
#[derive(Debug, Default)]
pub(crate) struct Matching {
    /// Which items open a link or image.
    link_opens: Vec<bool>,
    stacks: [Vec<Opener>; STACKS],
    /// Opening items of the links around the current item (rule 17).
    floors: Vec<usize>,
    /// Opening item and depth of each span that no other span contains yet.
    outer: Vec<(usize, usize)>,
}

impl Matching {
    fn clear(&mut self) {
        self.link_opens.clear();
        self.stacks.iter_mut().for_each(Vec::clear);
        self.floors.clear();
        self.outer.clear();
    }

    pub(crate) fn capacity_bytes(&self) -> usize {
        let openers: usize = self.stacks.iter().map(Vec::capacity).sum();
        self.link_opens.capacity()
            + openers * size_of::<Opener>()
            + self.floors.capacity() * size_of::<usize>()
            + self.outer.capacity() * size_of::<(usize, usize)>()
    }
}

/// Span nesting depth, tracked over the outermost spans formed so far.
struct Depth<'m> {
    limit: usize,
    outer: &'m mut Vec<(usize, usize)>,
}

impl Depth<'_> {
    /// Records a new span. It contains exactly the earlier spans that open at
    /// or after its opening item, because spans form from the inside out.
    fn enclose(&mut self, open: usize) -> Result<(), Error> {
        let mut inner = 0;
        while let Some(&(item, depth)) = self.outer.last() {
            if item < open {
                break;
            }
            inner = inner.max(depth);
            self.outer.pop();
        }
        if inner >= self.limit {
            return Err(Error::TooDeep { limit: self.limit });
        }
        self.outer.push((open, inner + 1));
        Ok(())
    }
}

/// Drops every opener after `item`: a span around `item` cannot be crossed.
fn discard_after(stacks: &mut [Vec<Opener>], item: usize) {
    for stack in stacks {
        while stack.last().is_some_and(|opener| opener.item > item) {
            stack.pop();
        }
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "one pass over the items holds the whole matching state"
)]
pub(crate) fn spans<T>(
    items: &[Item],
    links: &mut Vec<Link<T>>,
    depth_limit: usize,
    matching: &mut Matching,
    spans: &mut Vec<Span<T>>,
) -> Result<(), Error> {
    matching.clear();
    spans.clear();
    let Matching {
        link_opens,
        stacks,
        floors,
        outer,
    } = matching;
    link_opens.resize(items.len(), false);
    for link in &*links {
        link_opens[link.open] = true;
    }
    let mut links = links.drain(..).peekable();
    let mut depth = Depth {
        limit: depth_limit,
        outer,
    };
    let mut next = 0;

    while let Some(item) = items.get(next) {
        let index = next;
        next += 1;
        match *item {
            Item::Open { .. } if link_opens[index] => floors.push(index),
            Item::Close => {
                let Some(link) = links.next_if(|link| link.close == index) else {
                    continue;
                };
                discard_after(stacks, link.open);
                floors.pop();
                depth.enclose(link.open)?;
                spans.push(Span {
                    kind: if link.image {
                        Kind::Image(link.target)
                    } else {
                        Kind::Link(link.target)
                    },
                    open: link.open,
                    open_len: 1,
                    close: index,
                    close_len: 1,
                });
                next = link.end;
            }
            Item::Run {
                ch,
                len,
                before,
                after,
            } => {
                let run = Delimiter::new(ch, len, before, after);
                let mut remaining = len;
                let floor = floors.last().copied();
                while run.can_close && remaining > 0 {
                    let nearest = (0..STACKS)
                        .filter(|&stack| run.accepts(stack))
                        .filter_map(|stack| Some((stacks[stack].last()?.item, stack)))
                        .max()
                        .filter(|&(item, _)| floor.is_none_or(|floor| item > floor));
                    let Some((open, stack)) = nearest else {
                        break;
                    };
                    discard_after(stacks, open);
                    let Some(opener) = stacks[stack].last_mut() else {
                        break;
                    };
                    // Rules 13 and 14: take two whenever both sides have two.
                    let used = if remaining >= 2 && opener.remaining >= 2 {
                        2
                    } else {
                        1
                    };
                    opener.remaining -= used;
                    remaining -= used;
                    if opener.remaining == 0 {
                        stacks[stack].pop();
                    }
                    depth.enclose(open)?;
                    spans.push(Span {
                        kind: if used == 2 {
                            Kind::Strong
                        } else {
                            Kind::Emphasis
                        },
                        open,
                        open_len: used,
                        close: index,
                        close_len: used,
                    });
                }
                if run.can_open && remaining > 0 {
                    stacks[run.stack()].push(Opener {
                        item: index,
                        remaining,
                    });
                }
            }
            Item::Text | Item::Open { .. } => {}
        }
    }
    Ok(())
}
