// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! What the reader and the writer share: the open arrays, maps and tags, and
//! the keys of the open maps.

use crate::{Kind as Refusal, NaNKeyPolicy, Storage, storage::Buffer};
use core::cmp::Ordering;

use crate::{
    Error, Event, Kind,
    form::{Form, Run, append, common, lead, push},
    head::shortest,
};

/// Bytes that each key costs on top of its deterministic encoding.
const KEY_COST: u64 = 16;
/// Keys of a map in no order that are compared one by one, without an index.
const FEW: usize = 8;
/// Slots of a table that one key visits at most. With a sound hash a table of
/// a million keys has no such run.
const EFFORT: u32 = 128;
/// Slots that count for the comparison of two unequal keys with one hash.
const COMPARISON: u32 = 31;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Shape {
    #[default]
    Array,
    Map,
    Tag,
    /// Tag 2 or 3, whose content is a number.
    Big,
}

/// An open array, map or tag.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Frame {
    /// Items or pairs that have begun. A pair begins with its value.
    pub(crate) count: u64,
    declared: u64,
    /// Its place in the source.
    pub(crate) start: usize,
    pub(crate) definite: bool,
    pub(crate) shape: Shape,
    /// A map has a key whose value is still to come.
    pub(crate) value: bool,
}

impl Frame {
    pub(crate) fn remaining(&self) -> usize {
        if self.definite {
            usize::try_from(self.declared - self.count).unwrap_or(usize::MAX)
        } else {
            usize::MAX
        }
    }

    fn new(shape: Shape, declared: Option<u64>, start: usize) -> Self {
        Self {
            count: 0,
            declared: declared.unwrap_or(0),
            start,
            definite: declared.is_some(),
            shape,
            value: false,
        }
    }

    pub(crate) fn is_tag(&self) -> bool {
        matches!(self.shape, Shape::Tag | Shape::Big)
    }

    /// A definite array or map that has every item it declared.
    pub(crate) fn is_full(&self) -> bool {
        self.definite && !self.value && self.count == self.declared
    }

    /// An indefinite array or map that can end here.
    pub(crate) fn is_open_ended(&self) -> bool {
        !self.definite && !self.value && !self.is_tag()
    }

    /// Whether the next item is counted: one of an array, or a value.
    pub(crate) fn counts_next(&self) -> bool {
        self.shape == Shape::Array || self.value
    }
}

/// Where one event stands: its bytes in the source of the keys, and the offset
/// that an error names.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Place {
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) offset: usize,
}

#[derive(Debug, Default)]
pub(crate) struct Track<S: Storage> {
    pub(crate) frames: S::Frames<Frame, 4>,
    /// The major type of the indefinite string that is open.
    pub(crate) string: Option<u8>,
    /// The item is complete.
    pub(crate) done: bool,
    /// Absent where keys are not compared.
    pub(crate) keys: Option<Keys<S>>,
}

impl<S: Storage> Track<S> {
    pub(crate) fn policy(&self) -> NaNKeyPolicy {
        self.keys
            .as_ref()
            .map_or(NaNKeyPolicy::Signed, |keys| keys.policy)
    }
    pub(crate) fn top(&self) -> Option<Frame> {
        self.frames.last().copied()
    }

    /// Whether the next item is a key of the innermost map.
    pub(crate) fn at_key(&self) -> bool {
        self.string.is_none()
            && self
                .frames
                .last()
                .is_some_and(|top| top.shape == Shape::Map && !top.value)
    }

    /// Take an event that is valid here. Give whether it completes a key of
    /// the map that is innermost afterwards. After a refusal of a key the
    /// nesting has still advanced past the event.
    pub(crate) fn event(
        &mut self,
        source: &[u8],
        event: &Event<'_>,
        place: Place,
    ) -> Result<bool, Error> {
        if is_whole(event) {
            let policy = self.policy();
            let stands = || stands_for_itself(event, place.end - place.start, policy);
            match self.pass(source, place, stands) {
                Ok(key) => return Ok(key),
                Err(Some(error)) => return Err(error),
                Err(None) => {}
            }
        }
        self.advance(source, event, place)
    }

    /// Take an event that is a whole item. Do what [`Self::event`] does, or
    /// give an error of none, with nothing changed, where the event does not
    /// stand directly in an array or a map, or is or lies in a key while
    /// `stands` denies it: see [`stands_for_itself`].
    #[inline]
    pub(crate) fn pass(
        &mut self,
        source: &[u8],
        place: Place,
        stands: impl Fn() -> bool,
    ) -> Result<bool, Option<Error>> {
        if self.in_key() && !stands() {
            return Err(None);
        }
        let top = self.direct().ok_or(None)?;
        if top.counts_next() {
            top.count += 1;
            top.value = false;
            return Ok(false);
        }
        if self.keys.is_some() && !stands() {
            return Err(None);
        }
        if let Some(top) = self.frames.last_mut() {
            top.value = true;
        }
        if let Some(keys) = &mut self.keys {
            keys.whole(source, place)?;
        }
        Ok(true)
    }

    /// The innermost array or map, where an event that is a whole item stands
    /// in it directly: under no tag, in no string and in no key.
    #[inline]
    pub(crate) fn direct(&mut self) -> Option<&mut Frame> {
        if self.string.is_some()
            || self
                .keys
                .as_ref()
                .is_some_and(|keys| keys.building.is_some())
        {
            return None;
        }
        self.frames.last_mut().filter(|top| !top.is_tag())
    }

    /// Whether the next event lies in a key that began with an earlier event and
    /// is not being built.
    #[inline]
    pub(crate) fn in_key(&self) -> bool {
        self.keys.as_ref().is_some_and(|keys| keys.inside > 0)
    }

    pub(crate) fn retaining(&self) -> bool {
        self.keys
            .as_ref()
            .is_some_and(|keys| keys.inside > 0 || keys.building.is_some())
    }

    /// Whether the keys of the innermost map so far stand in ascending order
    /// in the source.
    pub(crate) fn ascending(&self) -> bool {
        self.keys
            .as_ref()
            .and_then(|keys| keys.maps.last())
            .is_some_and(|map| map.ascending && !map.has_built)
    }

    fn advance(&mut self, source: &[u8], event: &Event<'_>, place: Place) -> Result<bool, Error> {
        let refused = |kind: Refusal| Error {
            kind,
            offset: place.offset,
        };
        let (top, chunk) = (self.top(), self.string.is_some());
        let end = matches!(event, Event::End);
        let at_key = !end && self.at_key();
        if let Some(keys) = &mut self.keys
            && !keys.maps.is_empty()
            && (at_key || keys.inside > 0 || keys.building.is_some())
        {
            keys.before(source, event, place, (chunk, at_key), &self.frames)
                .map_err(refused)?;
        }
        if !chunk
            && !end
            && let Some(top) = self.frames.last_mut()
            && top.counts_next()
        {
            top.count += 1;
        }
        let complete = match *event {
            _ if chunk => {
                if end {
                    self.string = None;
                }
                end
            }
            Event::BeginBytes | Event::BeginText => {
                let major = if matches!(event, Event::BeginBytes) {
                    2
                } else {
                    3
                };
                self.string = Some(major);
                false
            }
            Event::BeginArray(count) => {
                push(
                    &mut self.frames,
                    Frame::new(Shape::Array, count, place.start),
                )
                .map_err(refused)?;
                false
            }
            Event::BeginMap(count) => {
                push(&mut self.frames, Frame::new(Shape::Map, count, place.start))
                    .map_err(refused)?;
                if let Some(keys) = &mut self.keys {
                    keys.open_map().map_err(refused)?;
                }
                false
            }
            Event::Tag(number) => {
                let big = matches!(number, 2 | 3);
                let shape = if big { Shape::Big } else { Shape::Tag };
                push(&mut self.frames, Frame::new(shape, None, place.start)).map_err(refused)?;
                false
            }
            Event::End => {
                self.frames.pop();
                if top.is_some_and(|top| top.shape == Shape::Map)
                    && let Some(keys) = &mut self.keys
                {
                    keys.close_map();
                }
                true
            }
            _ => true,
        };
        if !complete || !self.complete() {
            return Ok(false);
        }
        let depth = self.frames.len();
        if let Some(keys) = &mut self.keys {
            keys.complete(source, place, depth)?;
        }
        Ok(true)
    }

    /// Close the tags that an item completes. Give whether it was a key.
    fn complete(&mut self) -> bool {
        while let Some(top) = self.frames.last_mut() {
            match top.shape {
                Shape::Tag | Shape::Big => {
                    self.frames.pop();
                }
                Shape::Array => return false,
                Shape::Map => {
                    top.value = !top.value;
                    return top.value;
                }
            }
        }
        self.done = true;
        false
    }
}

/// The encoding of one key that stands for all equal keys: deterministic, with
/// zeros without a sign and NaNs under the selected policy.
#[derive(Clone, Copy, Debug, Default)]
struct Key {
    start: usize,
    end: usize,
    /// In the buffer of [`Keys`], and otherwise in the source.
    built: bool,
    /// The hash of the bytes, once the keys of the map have a table.
    hash: u32,
}

/// How an equal key is found among keys in no order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Search {
    #[default]
    /// One by one.
    List,
    Table,
    /// For keys that collide in the table.
    Tree,
}

/// A branch of the index over the keys of a map: a binary radix tree. Keys that
/// share the bits before `(byte, bit)` part here.
#[derive(Clone, Copy, Debug, Default)]
struct Branch {
    byte: usize,
    bit: u32,
    next: [Link; 2],
}

#[derive(Clone, Copy, Debug)]
enum Link {
    Branch(usize),
    Key(usize),
}

impl Default for Link {
    fn default() -> Self {
        Self::Key(0)
    }
}
/// The keys of one open map.
#[derive(Clone, Copy, Debug, Default)]
struct Map {
    run: Run,
    /// First of its keys, its slots, its branches and its built bytes.
    keys: usize,
    slots: usize,
    branches: usize,
    built: usize,
    search: Search,
    root: Option<Link>,
    /// Some key is in the buffer.
    has_built: bool,
    /// Each key so far is greater than the one before it.
    ascending: bool,
    charge: u64,
    /// The key being read: its place in the source and its offset for errors,
    /// and its place in the buffer.
    start: usize,
    offset: usize,
    build: usize,
    /// The bytes of the key before it in the source.
    previous: Option<(usize, usize)>,
}

/// What the source of the keys holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Source {
    /// Keys in any encoding.
    #[default]
    Any,
    /// The deterministic encoding of each key that is complete.
    Deterministic,
    /// The same, where keys out of ascending order are refused.
    Ordered,
}

#[derive(Debug, Default)]
pub(crate) struct Keys<S: Storage> {
    pub(crate) policy: NaNKeyPolicy,
    disabled: bool,
    source: Source,
    limit: u64,
    charge: u64,
    maps: S::Frames<Map, 1>,
    entries: S::Keys<Key, 4>,
    /// The tables of the open maps, each a power of two in length. A slot is
    /// empty as zero. Otherwise it holds the hash of a key above its place in
    /// the map, counted from one, in 32 bits each.
    slots: S::Slots,
    branches: S::Keys<Branch, 0>,
    built: S::Bytes,
    form: Form<S>,
    /// The depth of the map whose key is being built.
    building: Option<usize>,
    /// The open keys that are not one event and are not being built. A
    /// deterministic source holds the form of [`Key`] already, until a float
    /// with another sign comes.
    inside: usize,
    /// The outermost of them: its map in `maps` and the depth of that map.
    outer: (usize, usize),
}

impl<S: Storage> Keys<S> {
    pub(crate) fn new(work: usize, source: Source) -> Self {
        Self {
            source,
            limit: work as u64,
            ..Self::default()
        }
    }

    fn before(
        &mut self,
        source: &[u8],
        event: &Event<'_>,
        place: Place,
        (chunk, at_key): (bool, bool),
        frames: &[Frame],
    ) -> Result<(), Refusal> {
        let depth = frames.len();
        if at_key {
            let at = self.maps.len() - 1;
            let map = &mut self.maps[at];
            map.start = place.start;
            map.offset = place.offset;
            map.build = self.built.len();
            if self.building.is_some() {
                self.form.begin_key(self.built.len());
            } else if self.source != Source::Any {
                if self.inside == 0 {
                    self.outer = (at, depth);
                }
                self.inside += 1;
            } else if !stands_for_itself(event, place.end - place.start, self.policy) {
                self.building = Some(depth);
            }
        }
        if self.inside > 0 && event.is_signed(self.policy) {
            self.build_open_key(source, place.start, frames)?;
        }
        if self.building.is_some() {
            let top = frames.last().copied();
            self.form.push(
                &mut self.built,
                &event.as_key(self.policy),
                top,
                chunk,
                None,
                false,
            )?;
        }
        Ok(())
    }

    /// Build the outermost open key from here on. The source holds the form of
    /// [`Key`] up to `at`, so its bytes and the places in them move over. This
    /// happens once in that key, so its cost does not grow with the nesting.
    fn build_open_key(
        &mut self,
        source: &[u8],
        at: usize,
        frames: &[Frame],
    ) -> Result<(), Refusal> {
        let (outer, depth) = self.outer;
        let (start, base) = (self.maps[outer].start, self.built.len());
        let moved = |place: usize| place - start + base;
        append(&mut self.built, &source[start..at])?;
        self.maps[outer].build = base;
        let mut map = outer;
        for frame in &frames[depth..] {
            if frame.shape == Shape::Array {
                self.form.open(moved(frame.start), 0)?;
            } else if frame.shape == Shape::Map {
                map += 1;
                let end = self.maps.get(map + 1).map(|next| next.keys);
                let map = &mut self.maps[map];
                // Without meaning, and not used, before the first key.
                map.build = moved(map.start.max(start));
                self.form.open(moved(frame.start), map.build)?;
                for key in &self.entries[map.keys..end.unwrap_or(self.entries.len())] {
                    self.form.whole_key(moved(key.start), moved(key.end))?;
                }
            }
        }
        self.building = Some(depth);
        self.inside = 0;
        Ok(())
    }

    fn open_map(&mut self) -> Result<(), Refusal> {
        if self.disabled {
            return Ok(());
        }
        let map = Map {
            run: Run::default(),
            keys: self.entries.len(),
            slots: self.slots.len(),
            branches: self.branches.len(),
            built: self.built.len(),
            search: Search::List,
            root: None,
            has_built: false,
            ascending: true,
            charge: 0,
            start: 0,
            offset: 0,
            build: 0,
            previous: None,
        };
        push(&mut self.maps, map)
    }

    fn close_map(&mut self) {
        if let Some(map) = self.maps.pop() {
            self.charge -= map.charge;
            self.entries.truncate(map.keys);
            self.slots.truncate(map.slots);
            self.branches.truncate(map.branches);
            if self.building.is_none() {
                self.built.truncate(map.built);
            }
        }
    }

    /// Check a key that is one event and stands for itself.
    #[inline]
    fn whole(&mut self, source: &[u8], place: Place) -> Result<(), Error> {
        self.stands(source, place, place.offset)
    }

    /// Check a key whose bytes in the source are those at `place`, where the
    /// offset is that of its last event. `offset` is that of its first.
    #[inline]
    fn stands(&mut self, source: &[u8], place: Place, offset: usize) -> Result<(), Error> {
        let key = Key {
            start: place.start,
            end: place.end,
            built: false,
            hash: 0,
        };
        self.take(source, key, (place.start, place.end), offset, place.offset)
    }

    /// Check the key that ends with the event at `place`.
    fn complete(&mut self, source: &[u8], place: Place, depth: usize) -> Result<(), Error> {
        let Some(map) = self.maps.last_mut() else {
            return Ok(());
        };
        let (build, start, offset) = (map.build, map.start, map.offset);
        if self.inside > 0 {
            self.inside -= 1;
            let place = Place { start, ..place };
            return self.stands(source, place, offset);
        }
        let Some(outer) = self.building else {
            return self.whole(source, place);
        };
        if outer == depth {
            self.building = None;
        } else {
            self.form.end_key(self.built.len()).map_err(|kind| Error {
                kind,
                offset: place.offset,
            })?;
        }
        map.has_built = true;
        let key = Key {
            start: build,
            end: self.built.len(),
            built: true,
            hash: 0,
        };
        self.take(source, key, (start, place.end), offset, place.offset)
    }

    /// Compare, order and charge a key. `bytes` is its place in the source,
    /// `offset` that of its first event for errors and `last` that of its last.
    #[inline]
    fn take(
        &mut self,
        source: &[u8],
        key: Key,
        bytes: (usize, usize),
        offset: usize,
        last: usize,
    ) -> Result<(), Error> {
        let refuse = |kind| Error { kind, offset };
        let refused = |kind: Refusal| Error { kind, offset: last };
        let Some(map) = self.maps.last_mut() else {
            return Ok(());
        };
        // Inside a compound key, normalization can need the contained
        // ranges before this map closes. Keep those entries individually.
        let previous = map.run.previous();
        let compressed = map.keys == self.entries.len()
            && !key.built
            && self.inside == 0
            && self.building.is_none()
            && previous.is_none_or(|(start, end)| {
                compare(&source[start..end], &source[key.start..key.end]) == Ordering::Less
            })
            && map.run.accept(key.start, key.end);
        if !compressed {
            map.run
                .expand(&mut self.entries, |start, end| Key {
                    start,
                    end,
                    ..Key::default()
                })
                .map_err(refused)?;
            push(&mut self.entries, key).map_err(refused)?;
            let mut index = Index::<S> {
                source,
                built: &self.built,
                keys: &mut self.entries,
                slots: &mut self.slots,
                branches: &mut self.branches,
            };
            if !index.ascends(map) && index.repeats(map).map_err(refused)? {
                return Err(refuse(Kind::Duplicate));
            }
        }
        if self.source == Source::Ordered {
            // Where every key is its bytes in the source, the comparison of the
            // index settles their order too.
            if (map.has_built || !map.ascending)
                && let Some((start, end)) = map.previous
                && source[bytes.0..bytes.1] < source[start..end]
            {
                return Err(refuse(Kind::KeyOrder));
            }
            map.previous = Some(bytes);
        }
        let cost = KEY_COST + (key.end - key.start) as u64;
        if self.charge + cost > self.limit {
            return Err(refuse(Kind::Work));
        }
        self.charge += cost;
        map.charge += cost;
        Ok(())
    }
}

impl Event<'_> {
    /// The event that stands for all events which are equal in a key.
    #[inline]
    pub(crate) fn as_key(&self, policy: NaNKeyPolicy) -> Self {
        match *self {
            Event::Float(value) => Event::Float(value.as_key(policy)),
            other => other,
        }
    }

    /// Whether [`Self::as_key`] is another event.
    #[inline]
    pub(crate) fn is_signed(&self, policy: NaNKeyPolicy) -> bool {
        matches!(self, Event::Float(value) if value.as_key(policy) != *value)
    }
}

/// Whether an event is an item by itself, or a chunk of a string.
#[inline]
pub(crate) fn is_whole(event: &Event<'_>) -> bool {
    !matches!(
        event,
        Event::BeginBytes
            | Event::BeginText
            | Event::BeginArray(_)
            | Event::BeginMap(_)
            | Event::Tag(_)
            | Event::End
    )
}

/// Whether the `len` bytes of an event in the source are a whole key in the
/// form of [`Key`]. A float whose sign differs from that form is built.
#[inline]
pub(crate) fn stands_for_itself(event: &Event<'_>, len: usize, policy: NaNKeyPolicy) -> bool {
    match *event {
        _ if event.is_signed(policy) => false,
        _ if !is_whole(event) => false,
        _ => len as u64 == shortest(event),
    }
}

/// Order two keys by their bytes. The first eight decide without a call.
#[inline]
fn compare(a: &[u8], b: &[u8]) -> Ordering {
    match (a.first_chunk(), b.first_chunk()) {
        (Some(x), Some(y)) if x != y => u64::from_be_bytes(*x).cmp(&u64::from_be_bytes(*y)),
        _ => a.cmp(b),
    }
}

/// A hash of a key, the same on every target. Keys can be chosen to collide,
/// which [`Index::find`] bounds.
fn hash(key: &[u8]) -> u32 {
    const FACTOR: u64 = 0x9e37_79b9_7f4a_7c15;
    let mix = |state: u64, word: u64| {
        let state = (state ^ word).wrapping_mul(FACTOR);
        state ^ state >> 32
    };
    let (words, rest) = key.as_chunks::<8>();
    let mut state = key.len() as u64;
    for word in words {
        state = mix(state, u64::from_be_bytes(*word));
    }
    if !rest.is_empty() {
        state = mix(state, lead(rest));
    }
    // Only the high half of a product depends on every bit.
    (state.wrapping_mul(FACTOR) >> 32) as u32
}

/// The keys of all open maps, seen by the innermost.
struct Index<'a, S: Storage> {
    source: &'a [u8],
    built: &'a [u8],
    keys: &'a mut [Key],
    slots: &'a mut S::Slots,
    branches: &'a mut S::Keys<Branch, 0>,
}

impl<'a, S: Storage> Index<'a, S> {
    #[inline]
    fn bytes(&self, at: usize) -> &'a [u8] {
        let key = self.keys[at];
        let from = if key.built { self.built } else { self.source };
        &from[key.start..key.end]
    }

    /// Whether the last key is greater than every earlier key of its map, which
    /// takes one comparison while the keys arrive in ascending order.
    #[inline]
    fn ascends(&self, map: &mut Map) -> bool {
        let last = self.keys.len() - 1;
        if last > map.keys && map.ascending {
            map.ascending = compare(self.bytes(last), self.bytes(last - 1)) == Ordering::Greater;
        }
        map.ascending
    }

    /// Whether the last key equals an earlier key of its map.
    ///
    /// Few keys are compared one by one. A table serves the rest until keys
    /// collide in it. The tree then replaces it: a walk visits at most one
    /// branch for each bit of the new key, whatever the other keys are.
    fn repeats(&mut self, map: &mut Map) -> Result<bool, Refusal> {
        let last = self.keys.len() - 1;
        if map.search == Search::List {
            if last - map.keys <= FEW {
                let new = self.bytes(last);
                return Ok((map.keys..last).any(|at| self.bytes(at) == new));
            }
            for at in map.keys..last {
                self.keys[at].hash = hash(self.bytes(at));
            }
            map.search = Search::Table;
        }
        if map.search == Search::Table {
            self.keys[last].hash = hash(self.bytes(last));
            if let Some(found) = self.find(map)? {
                return Ok(found);
            }
            self.slots.truncate(map.slots);
            map.search = Search::Tree;
            for at in map.keys..last {
                self.insert(&mut map.root, at)?;
            }
        }
        self.insert(&mut map.root, last)
    }

    /// Add the last key to the table. Give whether an equal key is there
    /// already, or none where the table cannot hold the key at a bounded cost.
    fn find(&mut self, map: &Map) -> Result<Option<bool>, Refusal> {
        let last = self.keys.len() - 1;
        let count = last - map.keys + 1;
        if u32::try_from(count).is_err() {
            return Ok(None);
        }
        // At most half of the slots are in use.
        if 2 * count > self.slots.len() - map.slots {
            self.slots.truncate(map.slots);
            let len = (2 * count).next_power_of_two();
            self.slots.try_reserve(len)?;
            self.slots.resize(map.slots + len, 0);
            for at in map.keys..last {
                if self.seat(map, at, false).is_none() {
                    return Ok(None);
                }
            }
        }
        Ok(self.seat(map, last, true))
    }

    /// Place a key in the first empty slot from the one that its hash gives.
    /// Where it can repeat a key, compare it with each key of the same hash.
    #[inline]
    fn seat(&mut self, map: &Map, at: usize, can_repeat: bool) -> Option<bool> {
        let hash = self.keys[at].hash;
        let mask = self.slots.len() - map.slots - 1;
        let mut slot = hash as usize;
        let mut effort = 0;
        while effort < EFFORT {
            slot &= mask;
            let held = self.slots[map.slots + slot];
            if held == 0 {
                self.slots[map.slots + slot] = u64::from(hash) << 32 | (at - map.keys + 1) as u64;
                return Some(false);
            }
            effort += 1;
            if can_repeat && (held >> 32) == u64::from(hash) {
                let other = map.keys + (held & 0xffff_ffff) as usize - 1;
                if self.bytes(other) == self.bytes(at) {
                    return Some(true);
                }
                effort += COMPARISON;
            }
            slot += 1;
        }
        None
    }

    /// Add a key to the tree. Give whether an equal key is there already.
    fn insert(&mut self, root: &mut Option<Link>, at: usize) -> Result<bool, Refusal> {
        let Some(first) = *root else {
            *root = Some(Link::Key(at));
            return Ok(false);
        };
        let key = self.bytes(at);
        // Any key below the last branch shares with this one all the bits that
        // some key of the tree shares with it.
        let mut link = first;
        let nearest = loop {
            match link {
                Link::Key(found) => break self.bytes(found),
                Link::Branch(found) => {
                    let branch = &self.branches[found];
                    link = branch.next[side(key, branch.byte, branch.bit)];
                }
            }
        };
        // No complete item begins another, so unequal keys differ in a byte
        // that both have.
        let byte = common(key, nearest);
        if byte == key.len() {
            return Ok(true);
        }
        let bit = (key[byte] ^ nearest[byte]).leading_zeros();
        let mut parent = None;
        let mut link = first;
        while let Link::Branch(found) = link {
            let branch = &self.branches[found];
            if (branch.byte, branch.bit) > (byte, bit) {
                break;
            }
            let side = side(key, branch.byte, branch.bit);
            parent = Some((found, side));
            link = branch.next[side];
        }
        let mut next = [link; 2];
        next[side(key, byte, bit)] = Link::Key(at);
        let new = Link::Branch(self.branches.len());
        push(self.branches, Branch { byte, bit, next })?;
        match parent {
            Some((above, side)) => self.branches[above].next[side] = new,
            None => *root = Some(new),
        }
        Ok(false)
    }
}

/// The bit of a key at a branch. A key that has ended has zeros.
fn side(key: &[u8], byte: usize, bit: u32) -> usize {
    key.get(byte)
        .map_or(0, |byte| usize::from(byte >> (7 - bit) & 1))
}

impl<S: Storage> Track<S> {
    pub(crate) fn prepare(&mut self, w: crate::Workspace) -> Result<(), Kind> {
        self.frames.try_reserve(w.depth)?;
        let keys = self.keys.get_or_insert_with(Keys::default);
        keys.maps.try_reserve(w.depth)?;
        keys.entries.try_reserve(w.keys)?;
        keys.slots.try_reserve(w.slots)?;
        keys.branches.try_reserve(w.keys)?;
        keys.built.try_reserve(w.normalized)?;
        keys.form.prepare(w)
    }
    pub(crate) fn reset(&mut self) {
        self.done = false;
        self.string = None;
        self.frames.clear();
        if let Some(keys) = &mut self.keys {
            keys.clear();
        }
    }
    pub(crate) fn bytes(&self) -> usize {
        self.frames.heap_bytes()
            + self.keys.as_ref().map_or(0, |k| {
                k.maps.heap_bytes()
                    + k.entries.heap_bytes()
                    + k.slots.heap_bytes()
                    + k.branches.heap_bytes()
                    + k.built.heap_bytes()
                    + k.form.bytes()
            })
    }
    pub(crate) fn exchange(&mut self, other: &mut Self) {
        core::mem::swap(&mut self.frames, &mut other.frames);
        if let Some(fresh) = &mut self.keys {
            let kept = other.keys.get_or_insert_with(Keys::default);
            core::mem::swap(fresh, kept);
            fresh.source = kept.source;
            fresh.limit = kept.limit;
            fresh.policy = kept.policy;
        }
    }
}

impl<S: Storage> Keys<S> {
    fn clear(&mut self) {
        self.disabled = false;
        self.charge = 0;
        self.maps.clear();
        self.entries.clear();
        self.slots.clear();
        self.branches.clear();
        self.built.clear();
        self.form.reset();
        self.building = None;
        self.inside = 0;
    }
    pub(crate) fn disable(&mut self) {
        self.clear();
        self.disabled = true;
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec::Vec;

    use super::{Keys, Place, Search, Source, Track};
    use crate::{Error, Event, Fixed, Kind, Options, Reader};
    type TestStorage = Fixed<2, 128, 16, 256>;

    /// A map of indefinite length with these keys, each over null.
    fn map_of(keys: &[u16]) -> Vec<u8> {
        let mut map = Vec::from([0xbf]);
        for key in keys {
            map.push(0x42);
            map.extend(key.to_be_bytes());
            map.push(0xf6);
        }
        map.push(0xff);
        map
    }

    /// Take the pairs of [`map_of`] as a reader does, up to the first refusal,
    /// and give how the keys are then searched. From the key at `full` on, a
    /// table of keys has no free slot, which is what keys that collide lead to:
    /// its search ends and the fallback starts.
    fn take(map: &[u8], full: usize, work: usize) -> (Result<(), Error>, Search) {
        let place = |start, end| Place {
            start,
            end,
            offset: start,
        };
        let mut track = Track::<TestStorage> {
            keys: Some(Keys::new(work, Source::Any)),
            ..Track::default()
        };
        let mut verdict = track
            .event(map, &Event::BeginMap(None), place(0, 1))
            .map(|_key| ());
        let (pairs, _) = map[1..map.len() - 1].as_chunks::<4>();
        for (at, pair) in pairs.iter().enumerate() {
            if verdict.is_err() {
                break;
            }
            if at >= full
                && let Some(keys) = &mut track.keys
                && keys.maps.iter().any(|map| map.search == Search::Table)
            {
                keys.slots.fill(1);
            }
            let start = 1 + 4 * at;
            let key = Event::Bytes(&pair[1..3]);
            verdict = track
                .event(map, &key, place(start, start + 3))
                .and_then(|_key| track.event(map, &Event::Null, place(start + 3, start + 4)))
                .map(|_key| ());
        }
        let open = track.keys.as_ref().and_then(|keys| keys.maps.last());
        (verdict, open.expect("the map stays open").search)
    }

    /// The fallback for keys that collide decides as the table does: distinct
    /// keys pass, an equal key is refused where it stands and each key has the
    /// same charge.
    #[test]
    fn keys_in_the_fallback_are_compared_and_charged_as_in_the_table() {
        // 100 distinct keys in no order, each of three bytes encoded.
        let distinct: Vec<u16> = (0..100).map(|at| at * 37 % 101 * 649).collect();
        let charge = 100 * (16 + 3);
        let refused = |kind, offset| Err(Error { kind, offset });
        // The fallback starts never, with the first table, halfway or with the
        // key that follows the distinct ones.
        for full in [usize::MAX, 0, 50, 100] {
            let map = map_of(&distinct);
            let search = if full < 100 {
                Search::Tree
            } else {
                Search::Table
            };
            assert_eq!(take(&map, full, charge), (Ok(()), search), "{full}");
            let short = refused(Kind::Work, 1 + 99 * 4);
            assert_eq!(take(&map, full, charge - 1), (short, search), "{full}");
            for repeated in [distinct[0], distinct[50], distinct[99]] {
                let mut keys = distinct.clone();
                keys.push(repeated);
                let map = map_of(&keys);
                let wanted = refused(Kind::Duplicate, 1 + 100 * 4);
                let search = if full <= 100 {
                    Search::Tree
                } else {
                    Search::Table
                };
                assert_eq!(take(&map, full, charge), (wanted, search), "{full}");
                // The reader, which meets no full table, agrees.
                assert_eq!(
                    Reader::<TestStorage>::new(&map, Options::default()).and_then(Reader::finish),
                    wanted
                );
            }
        }
    }
}
