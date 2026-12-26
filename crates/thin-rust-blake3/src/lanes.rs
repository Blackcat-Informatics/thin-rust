// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The arithmetic that every vector width shares: several independent
//! compressions side by side, one in each lane.
//!
//! A module gives the vector type `V`, which holds the same word of every
//! compression, `load_block` and `finish`. `lanes!` writes the rest once for each width.
//! The functions it writes are safe: they need the processor features they are
//! compiled for and nothing else.

use crate::kernel::REGISTERS;
use crate::portable::{BLOCK_LEN, CHUNK_LEN, Words};
use crate::tree::{Mode, Node};

/// The blocks of a whole chunk.
pub(crate) const CHUNK_BLOCKS: usize = CHUNK_LEN / BLOCK_LEN;

/// Joins the last two to four chaining values of a tree, as `tree` returns
/// them, on the general registers.
pub(crate) fn finish(cv: &[Words; 4], count: usize, mode: &Mode, top: Option<u32>) -> [u32; 16] {
    let parent = |left: &Words, right: &Words| {
        Node::parent(left, right, mode).chaining_on(REGISTERS.compress)
    };
    let [first, second, third, fourth] = cv;
    let (left, right) = match count {
        2 => (*first, *second),
        // The third has no sibling and moves up as it is.
        3 => (parent(first, second), *third),
        _ => (parent(first, second), parent(third, fourth)),
    };
    let mut node = Node::parent(&left, &right, mode);
    if let Some(flags) = top {
        node.flags |= flags;
        let above = node.chaining_on(REGISTERS.compress);
        node.words[..8].copy_from_slice(&above);
    }
    node.words
}

/// The `finish` of a module whose vectors have a slow single compression.
macro_rules! finish_on_registers {
    ($feature:literal) => {
        #[inline]
        #[target_feature(enable = $feature)]
        fn finish(cv: &[V; 8], count: usize, mode: &Mode, top: Option<u32>) -> [u32; 16] {
            let columns = cv.map(|word| word.store());
            let cv = core::array::from_fn(|lane| core::array::from_fn(|word| columns[word][lane]));
            crate::lanes::finish(&cv, count, mode, top)
        }
    };
}
pub(crate) use finish_on_registers;

/// Defines `tree`, `messages` and `expand` for vectors of `$width` words.
///
/// The module has `V` with `splat`, `load`, `store`, `add`, `xor`, `rotr`,
/// `select` and `deal`, `load_block`, which turns one block of each lane
/// into its sixteen words, and `finish`, which does what [`finish`] does with
/// the chaining values in the first lanes.
///
/// `$alone` is the most bytes for which one compression after the other takes
/// less time than a group of chunks in the lanes, which costs the same for any
/// number of chunks.
macro_rules! lanes {
    ($feature:literal, $width:literal, $alone:literal) => {
        use crate::kernel::{GROUPS, REGISTERS};
        use crate::lanes::CHUNK_BLOCKS;
        use crate::portable::{Block, CHUNK_LEN, IV, Words, flag, halves, rounds};
        use crate::tree::{Hash, Mode, Node, chunk, cv_bytes};

        /// The number of compressions side by side.
        pub(crate) const WIDTH: usize = $width;
        /// [`Lanes::alone`](crate::kernel::Lanes::alone) of this module.
        pub(crate) const ALONE: usize = $alone;

        /// The state after the seven rounds.
        macro_rules! permuted {
            ($cv:expr, $m:expr, $low:expr, $high:expr, $length:expr, $flags:expr) => {{
                let cv: &[V; 8] = $cv;
                let m: &[V; 16] = $m;
                let mut v = [V::splat(0); 16];
                v[..8].copy_from_slice(cv);
                for (word, iv) in v[8..12].iter_mut().zip(IV) {
                    *word = V::splat(iv);
                }
                v[12] = $low;
                v[13] = $high;
                v[14] = $length;
                v[15] = $flags;
                macro_rules! mix {
                    ($a:expr, $b:expr, $c:expr, $d:expr, $x:expr, $y:expr) => {
                        v[$a] = v[$a].add(m[$x]).add(v[$b]);
                        v[$d] = v[$d].xor(v[$a]).rotr::<16, 16>();
                        v[$c] = v[$c].add(v[$d]);
                        v[$b] = v[$b].xor(v[$c]).rotr::<12, 20>();
                        v[$a] = v[$a].add(m[$y]).add(v[$b]);
                        v[$d] = v[$d].xor(v[$a]).rotr::<8, 24>();
                        v[$c] = v[$c].add(v[$d]);
                        v[$b] = v[$b].xor(v[$c]).rotr::<7, 25>();
                    };
                }
                rounds!(mix);
                v
            }};
        }

        /// The chaining values after one compression in each lane.
        macro_rules! compressed {
            ($cv:expr, $m:expr, $low:expr, $high:expr, $length:expr, $flags:expr) => {{
                let v = permuted!($cv, $m, $low, $high, $length, $flags);
                let mut cv = [V::splat(0); 8];
                for (word, out) in cv.iter_mut().enumerate() {
                    *out = v[word].xor(v[word + 8]);
                }
                cv
            }};
        }

        #[inline]
        #[target_feature(enable = $feature)]
        fn splat(words: &Words) -> [V; 8] {
            let mut lanes = [V::splat(0); 8];
            for (lane, word) in lanes.iter_mut().zip(words) {
                *lane = V::splat(*word);
            }
            lanes
        }

        /// The counters from `first` on, one for each lane.
        #[inline]
        #[target_feature(enable = $feature)]
        fn count_from(first: u64) -> [V; 2] {
            let counters: [[u32; 2]; WIDTH] =
                core::array::from_fn(|lane| halves(first.wrapping_add(lane as u64)));
            [
                V::load(core::array::from_fn(|lane| counters[lane][0])),
                V::load(core::array::from_fn(|lane| counters[lane][1])),
            ]
        }

        /// All ones in the lanes for which `pick` is true.
        #[inline]
        #[target_feature(enable = $feature)]
        fn mask(pick: [bool; WIDTH]) -> V {
            V::load(pick.map(|yes| if yes { u32::MAX } else { 0 }))
        }

        /// The chaining values of whole chunks that follow each other. `run` is
        /// the same loop over lanes that lie apart. That form is about 4%
        /// slower here, so long input has its own.
        #[target_feature(enable = $feature)]
        fn whole_chunks(
            chunks: &[[Block; CHUNK_BLOCKS]; WIDTH],
            counter: u64,
            mode: &Mode,
        ) -> [V; 8] {
            let [low, high] = count_from(counter);
            let mut cv = splat(&mode.key);
            for block in 0..CHUNK_BLOCKS {
                let m = load_block(&core::array::from_fn(|lane| &chunks[lane][block]));
                // Without a branch, so that the message stays in registers.
                let start = u32::from(block == 0) * flag::CHUNK_START;
                let end = u32::from(block + 1 == CHUNK_BLOCKS) * flag::CHUNK_END;
                let flags = mode.flags | start | end;
                cv = compressed!(&cv, &m, low, high, V::splat(64), V::splat(flags));
            }
            cv
        }

        /// The chaining values after one block of each lane, where the blocks
        /// differ in length or in flags.
        ///
        /// It stays a function of its own, because inside a caller with much
        /// other state the rounds lose registers to that state.
        #[inline(never)]
        #[target_feature(enable = $feature)]
        fn step(
            cv: &[V; 8],
            blocks: &[&Block; WIDTH],
            [low, high]: [V; 2],
            length: V,
            flags: V,
        ) -> [V; 8] {
            let m = load_block(blocks);
            compressed!(cv, &m, low, high, length, flags)
        }

        /// The chaining values after the first blocks of a chunk in each lane,
        /// as many as every lane has. None of them is the last of its chunk.
        ///
        /// A function of its own for the same reason as `step`.
        #[inline(never)]
        #[target_feature(enable = $feature)]
        fn run(
            lanes: &[&[Block]; WIDTH],
            blocks: usize,
            [low, high]: [V; 2],
            mode: &Mode,
        ) -> [V; 8] {
            let mut cv = splat(&mode.key);
            for block in 0..blocks {
                let m = load_block(&core::array::from_fn(|lane| &lanes[lane][block]));
                let flags = mode.flags | (u32::from(block == 0) * flag::CHUNK_START);
                cv = compressed!(&cv, &m, low, high, V::splat(64), V::splat(flags));
            }
            cv
        }

        /// The chaining values of chunks of any length, one for each part. The
        /// flags in `last` go to the last block of each. A lane without a part
        /// holds nothing of use.
        #[target_feature(enable = $feature)]
        fn chunks(parts: &[&[u8]], counter: [V; 2], last: &[u32; WIDTH], mode: &Mode) -> [V; 8] {
            let mut tails = [[0; 64]; WIDTH];
            let mut used = [0; WIDTH];
            let mut lengths = [0; WIDTH];
            for (lane, part) in parts.iter().enumerate().take(WIDTH) {
                let whole = part.len().saturating_sub(1) / 64;
                let tail = &part[whole * 64..];
                tails[lane][..tail.len()].copy_from_slice(tail);
                used[lane] = whole + 1;
                #[expect(clippy::cast_possible_truncation, reason = "at most 64")]
                {
                    lengths[lane] = tail.len() as u32;
                }
            }
            let live = &used[..parts.len().min(WIDTH)];
            let most = live.iter().copied().max().unwrap_or(0);
            let least = live.iter().copied().min().unwrap_or(0);
            // Every lane has these whole and goes on after them. An idle lane
            // repeats the first.
            let together = least.saturating_sub(1);
            let first = parts.first().copied().unwrap_or(&[]);
            let whole = core::array::from_fn(|lane| {
                parts.get(lane).copied().unwrap_or(first).as_chunks().0
            });
            let mut cv = run(&whole, together, counter, mode);
            for block in together..most {
                let blocks = core::array::from_fn(|lane| match whole[lane].get(block) {
                    Some(whole) if block + 1 < used[lane] => whole,
                    _ => &tails[lane],
                });
                let flags = mode.flags | if block == 0 { flag::CHUNK_START } else { 0 };
                let (length, flags) = if used.contains(&(block + 1)) {
                    let ends = |lane: usize| used[lane] == block + 1;
                    (
                        V::load(core::array::from_fn(|lane| {
                            if ends(lane) { lengths[lane] } else { 64 }
                        })),
                        V::load(core::array::from_fn(|lane| {
                            flags | if ends(lane) { last[lane] } else { 0 }
                        })),
                    )
                } else {
                    (V::splat(64), V::splat(flags))
                };
                let next = step(&cv, &blocks, counter, length, flags);
                if block < least {
                    cv = next;
                } else {
                    let running = mask(used.map(|used| block < used));
                    for (word, next) in cv.iter_mut().zip(next) {
                        *word = word.select(running, next);
                    }
                }
            }
            cv
        }

        /// The chaining values of the nodes above pairs of children: the first
        /// two of `left` in lane 0, and so on through `right`.
        #[inline]
        #[target_feature(enable = $feature)]
        fn pairs(left: &[V; 8], right: &[V; 8]) -> [V; 16] {
            let mut m = [V::splat(0); 16];
            for word in 0..8 {
                [m[word], m[word + 8]] = left[word].deal(right[word]);
            }
            m
        }

        #[target_feature(enable = $feature)]
        fn parents(m: &[V; 16], flags: u32, mode: &Mode) -> [V; 8] {
            let zero = V::splat(0);
            let flags = V::splat(mode.flags | flag::PARENT | flags);
            compressed!(&splat(&mode.key), m, zero, zero, V::splat(64), flags)
        }

        /// The chaining values in the lanes, one array for each.
        #[inline]
        #[target_feature(enable = $feature)]
        fn rows(cv: &[V; 8]) -> [Words; WIDTH] {
            let columns = cv.map(|word| word.store());
            core::array::from_fn(|lane| core::array::from_fn(|word| columns[word][lane]))
        }

        /// Reduces the first `count` chaining values, two or more, to the last
        /// two to four of their tree. The module's `finish` joins those, which
        /// would leave most lanes idle. Returns how many are left.
        #[inline]
        #[target_feature(enable = $feature)]
        fn reduce(groups: &mut [[V; 8]], mut count: usize, mode: &Mode) -> usize {
            let key = splat(&mode.key);
            let zero = V::splat(0);
            let flags = V::splat(mode.flags | flag::PARENT);
            while count > 4 {
                let full = count / 2;
                let next = count.div_ceil(2);
                for group in 0..next.div_ceil(WIDTH) {
                    let left = groups[2 * group];
                    let right = groups.get(2 * group + 1).copied().unwrap_or(left);
                    let m = pairs(&left, &right);
                    let mut above = compressed!(&key, &m, zero, zero, V::splat(64), flags);
                    if full < next && full / WIDTH == group {
                        // The last of an odd number moves up as it is.
                        let single = mask(core::array::from_fn(|lane| lane == full % WIDTH));
                        for (above, below) in above.iter_mut().zip(m) {
                            *above = above.select(single, below);
                        }
                    }
                    groups[group] = above;
                }
                count = next;
            }
            count
        }

        /// The two chaining values below the top of the tree over `data`, or
        /// with `top` the chaining value of the top itself, whose compression
        /// takes those flags. The data has more than one chunk and at most
        /// `GROUPS` times `WIDTH` chunks.
        #[target_feature(enable = $feature)]
        pub(crate) fn tree(data: &[u8], counter: u64, mode: &Mode, top: Option<u32>) -> [u32; 16] {
            // Fewer groups for a short tree, because all of them are zeroed.
            if data.len() <= WIDTH * CHUNK_LEN {
                tree_in_groups::<1>(data, counter, mode, top)
            } else if data.len() <= 4 * WIDTH * CHUNK_LEN {
                tree_in_groups::<4>(data, counter, mode, top)
            } else {
                tree_in_groups::<GROUPS>(data, counter, mode, top)
            }
        }

        /// [`tree`] with at most `N` groups of chunks.
        #[target_feature(enable = $feature)]
        fn tree_in_groups<const N: usize>(
            data: &[u8],
            counter: u64,
            mode: &Mode,
            top: Option<u32>,
        ) -> [u32; 16] {
            let mut groups = [[V::splat(0); 8]; N];
            let mut first = counter;
            for (group, part) in groups.iter_mut().zip(data.chunks(WIDTH * CHUNK_LEN)) {
                *group = match part.as_chunks().0.as_chunks().0.first_chunk() {
                    Some(whole) => whole_chunks(whole, first, mode),
                    None if part.len() <= ALONE => one_by_one(part, first, mode),
                    None => part_of_a_group(part, first, mode),
                };
                first += WIDTH as u64;
            }
            let count = reduce(&mut groups, data.len().div_ceil(CHUNK_LEN), mode);
            finish(&groups[0], count, mode, top)
        }

        /// The chaining values of the few chunks of `data`, each computed on the
        /// general registers.
        #[target_feature(enable = $feature)]
        fn one_by_one(data: &[u8], counter: u64, mode: &Mode) -> [V; 8] {
            let mut columns = [[0; WIDTH]; 8];
            for (lane, part) in data.chunks(CHUNK_LEN).enumerate().take(WIDTH) {
                let last = chunk(&REGISTERS, part, counter + lane as u64, mode);
                let cv = last.chaining_on(REGISTERS.compress);
                for (column, word) in columns.iter_mut().zip(cv) {
                    column[lane] = word;
                }
            }
            columns.map(|column| V::load(column))
        }

        /// The chaining values of the chunks of `data`, which end early or do
        /// not fill the lanes. A lane without a chunk holds nothing of use.
        #[target_feature(enable = $feature)]
        fn part_of_a_group(data: &[u8], counter: u64, mode: &Mode) -> [V; 8] {
            // The last chunk stands apart, filled up with zeros. It alone ends
            // in block `end`.
            let (whole, _) = data.as_chunks::<64>().0.as_chunks::<CHUNK_BLOCKS>();
            let ends = data.len().div_ceil(CHUNK_LEN) - 1;
            let tail = &data[ends * CHUNK_LEN..];
            let end = (tail.len() - 1) / 64;
            let mut last = [[0; 64]; CHUNK_BLOCKS];
            last.as_flattened_mut()[..tail.len()].copy_from_slice(tail);
            #[expect(clippy::cast_possible_truncation, reason = "at most 64")]
            let length = (tail.len() - 64 * end) as u32;
            let lanes: [&[Block; CHUNK_BLOCKS]; WIDTH] =
                core::array::from_fn(|lane| if lane < ends { &whole[lane] } else { &last });
            let is_last = mask(core::array::from_fn(|lane| lane == ends));

            let [low, high] = count_from(counter);
            let mut cv = splat(&mode.key);
            for block in 0..CHUNK_BLOCKS {
                let m = load_block(&core::array::from_fn(|lane| &lanes[lane][block]));
                let start = u32::from(block == 0) * flag::CHUNK_START;
                let ends = u32::from(block + 1 == CHUNK_BLOCKS) * flag::CHUNK_END;
                let mut flags = V::splat(mode.flags | start | ends);
                let mut lengths = V::splat(64);
                if block == end {
                    let ending = V::splat(mode.flags | start | flag::CHUNK_END);
                    flags = flags.select(is_last, ending);
                    lengths = lengths.select(is_last, V::splat(length));
                }
                let next = compressed!(&cv, &m, low, high, lengths, flags);
                for (word, mut next) in cv.iter_mut().zip(next) {
                    if block > end {
                        next = next.select(is_last, *word);
                    }
                    *word = next;
                }
            }
            cv
        }

        /// The digests of up to `WIDTH` messages, each of at most four chunks.
        #[target_feature(enable = $feature)]
        pub(crate) fn messages(inputs: &[&[u8]], out: &mut [Hash], mode: &Mode) {
            let mut lengths = [0; WIDTH];
            for (length, input) in lengths.iter_mut().zip(inputs) {
                *length = input.len().div_ceil(CHUNK_LEN).max(1);
            }
            let count = lengths.iter().copied().max().unwrap_or(0).min(4);
            let last = lengths.map(|n| flag::CHUNK_END | if n == 1 { flag::ROOT } else { 0 });
            let mut below = [[V::splat(0); 8]; 4];
            for (index, cv) in below[..count].iter_mut().enumerate() {
                let mut parts: [&[u8]; WIDTH] = [&[]; WIDTH];
                for (part, input) in parts.iter_mut().zip(inputs) {
                    *part = input.chunks(CHUNK_LEN).nth(index).unwrap_or(&[]);
                }
                let [low, high] = halves(index as u64);
                let counter = [V::splat(low), V::splat(high)];
                *cv = chunks(&parts[..inputs.len().min(WIDTH)], counter, &last, mode);
            }
            let roots = rows(&tops(&below, &lengths, count, mode));
            for (digest, root) in out.iter_mut().zip(&roots) {
                *digest = Hash(cv_bytes(root));
            }
        }

        /// The root of each message from the chaining values of its chunks. A
        /// message of one chunk has its root already.
        #[target_feature(enable = $feature)]
        fn tops(
            below: &[[V; 8]; 4],
            lengths: &[usize; WIDTH],
            count: usize,
            mode: &Mode,
        ) -> [V; 8] {
            let [first, second, third, fourth] = below;
            let either = |no: &[V; 8], yes: &[V; 8], least: usize| {
                let mask = mask(lengths.map(|n| n >= least));
                let mut picked = *no;
                for (word, yes) in picked.iter_mut().zip(yes) {
                    *word = word.select(mask, *yes);
                }
                picked
            };
            let join = |left: &[V; 8], right: &[V; 8], flags: u32| {
                let mut m = [V::splat(0); 16];
                m[..8].copy_from_slice(left);
                m[8..].copy_from_slice(right);
                parents(&m, flags, mode)
            };
            let (mut left, mut right) = (*first, *second);
            if count > 2 {
                let mut end = *third;
                if count > 3 {
                    end = either(third, &join(third, fourth, 0), 4);
                }
                left = either(first, &join(first, second, 0), 3);
                right = either(second, &end, 3);
            }
            if count < 2 {
                return left;
            }
            either(first, &join(&left, &right, flag::ROOT), 2)
        }

        /// Fills up to `WIDTH` blocks with root output from block `number` on.
        #[target_feature(enable = $feature)]
        pub(crate) fn expand(root: &Node, number: u64, out: &mut [Block]) {
            let cv = splat(&root.cv);
            let m = root.words.map(|word| V::splat(word));
            let [low, high] = count_from(number);
            let flags = V::splat(root.flags | flag::ROOT);
            let v = permuted!(&cv, &m, low, high, V::splat(root.length), flags);
            let mut columns = [[0; WIDTH]; 16];
            for word in 0..8 {
                columns[word] = v[word].xor(v[word + 8]).store();
                columns[word + 8] = v[word + 8].xor(cv[word]).store();
            }
            for (lane, block) in out.iter_mut().enumerate().take(WIDTH) {
                for (bytes, column) in block.as_chunks_mut::<4>().0.iter_mut().zip(&columns) {
                    *bytes = column[lane].to_le_bytes();
                }
            }
        }
    };
}
pub(crate) use lanes;
