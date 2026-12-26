// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The modes, the nodes of the tree and the shape of the tree.

use core::fmt;

use crate::kernel::{Compress, Kernel, Lanes, Single};
use crate::portable::{BLOCK_LEN, CHUNK_LEN, IV, Words, flag, halves, words};
use crate::secret::wipe;
use crate::{Blake3Backend, OutputReader};

/// The key and the domain flags that every compression of a mode takes.
///
/// The key is overwritten on drop.
#[derive(Clone)]
pub(crate) struct Mode {
    pub(crate) key: Words,
    pub(crate) flags: u32,
}

/// The unkeyed mode.
pub(crate) static HASH: Mode = Mode::unkeyed(0);

impl Mode {
    pub(crate) const fn unkeyed(flags: u32) -> Self {
        Self { key: IV, flags }
    }

    fn with_key(key: &[u8; 32], flags: u32) -> Self {
        let key = words(key);
        Self { key, flags }
    }

    pub(crate) fn keyed(key: &[u8; 32]) -> Self {
        Self::with_key(key, flag::KEYED_HASH)
    }

    /// The mode that takes key material under `context`.
    pub(crate) fn derive_key(kernel: &Kernel, context: &str) -> Self {
        let mode = Self::unkeyed(flag::DERIVE_KEY_CONTEXT);
        let key = hash_on(kernel, context.as_bytes(), &mode);
        Self::with_key(&key.0, flag::DERIVE_KEY_MATERIAL)
    }
}

impl Drop for Mode {
    fn drop(&mut self) {
        if is_secret(self.flags) {
            wipe(&mut self.key);
        }
    }
}

/// Whether the flags are those of a mode that starts from a key. The other modes
/// start from a constant of the specification.
#[inline]
pub(crate) const fn is_secret(flags: u32) -> bool {
    flags & (flag::KEYED_HASH | flag::DERIVE_KEY_MATERIAL) != 0
}

/// The empty node, which overwrites one that is no longer used.
impl Default for Node {
    fn default() -> Self {
        Self::EMPTY
    }
}

/// The inputs of the last compression of a chunk or a parent. It gives a
/// chaining value inside the tree, and output bytes at the root.
#[derive(Clone, Copy)]
pub(crate) struct Node {
    pub(crate) cv: Words,
    pub(crate) words: [u32; 16],
    pub(crate) counter: u64,
    pub(crate) length: u32,
    pub(crate) flags: u32,
}

impl Node {
    pub(crate) const EMPTY: Self = Self {
        cv: [0; 8],
        words: [0; 16],
        counter: 0,
        length: 0,
        flags: 0,
    };

    /// The parent of the two chaining values in `words`.
    #[inline]
    pub(crate) fn above(words: [u32; 16], mode: &Mode) -> Self {
        Self {
            cv: mode.key,
            words,
            counter: 0,
            length: 64,
            flags: flag::PARENT | mode.flags,
        }
    }

    #[inline]
    pub(crate) fn parent(left: &Words, right: &Words, mode: &Mode) -> Self {
        let mut words = [0; 16];
        words[..8].copy_from_slice(left);
        words[8..].copy_from_slice(right);
        Self::above(words, mode)
    }

    #[inline]
    pub(crate) fn chaining(&self, kernel: &Kernel) -> Words {
        self.chaining_on(kernel.single.compress)
    }

    #[inline]
    pub(crate) fn chaining_on(&self, compress: Compress<Words>) -> Words {
        compress(&self.cv, &self.words, self.counter, self.length, self.flags)
    }

    /// The block of root output with this number.
    #[inline]
    pub(crate) fn output(&self, kernel: &Kernel, number: u64) -> [u32; 16] {
        let flags = self.flags | flag::ROOT;
        (kernel.single.output)(&self.cv, &self.words, number, self.length, flags)
    }

    /// The digest, which is the start of the first block of root output. That
    /// block has the number zero, as has the first chunk, and a parent has none.
    #[inline]
    pub(crate) fn root(&self, kernel: &Kernel) -> Hash {
        let flags = self.flags | flag::ROOT;
        let cv = (kernel.single.compress)(&self.cv, &self.words, 0, self.length, flags);
        Hash(cv_bytes(&cv))
    }
}

#[inline]
fn first_half(words: &[u32; 16]) -> Words {
    core::array::from_fn(|word| words[word])
}

#[inline]
pub(crate) fn cv_bytes(words: &Words) -> [u8; 32] {
    let mut bytes = [0; 32];
    for (bytes, word) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(words) {
        *bytes = word.to_le_bytes();
    }
    bytes
}

/// Puts the words of a block of at most 64 bytes in `filled`, which holds zeros.
///
/// It goes in quarters of a block and writes each word once, where the
/// compression reads it. A read in vectors of words that were just written in
/// smaller parts makes the processor wait, and a copy of a varying number of
/// bytes or one more move of the words leads to one.
#[inline]
fn fill_words(filled: &mut [u32; 16], block: &[u8]) {
    if block.len() == BLOCK_LEN {
        *filled = words(block);
        return;
    }
    let (quarters, _) = filled.as_chunks_mut::<4>();
    let (whole, rest) = block.as_chunks::<16>();
    for (quarter, bytes) in quarters.iter_mut().zip(whole) {
        *quarter = words(bytes);
    }
    if let (false, Some(quarter)) = (rest.is_empty(), quarters.get_mut(whole.len())) {
        *quarter = last_quarter(rest);
    }
}

/// The words of less than 16 bytes, filled up with zeros.
#[inline]
fn last_quarter(bytes: &[u8]) -> [u32; 4] {
    let (whole, rest) = bytes.as_chunks::<4>();
    let last = match bytes.last_chunk::<4>() {
        // The last four bytes, without those of the word before.
        Some(end) => {
            let end = u64::from(u32::from_le_bytes(*end)) << (8 * rest.len());
            halves(end)[1]
        }
        None => rest
            .iter()
            .rev()
            .fold(0, |word, &byte| word << 8 | u32::from(byte)),
    };
    core::array::from_fn(|word| match whole.get(word) {
        Some(bytes) => u32::from_le_bytes(*bytes),
        None if word == whole.len() => last,
        None => 0,
    })
}

/// The number of the bytes of a block.
#[expect(clippy::cast_possible_truncation, reason = "at most 64")]
const fn length_of(block: &[u8]) -> u32 {
    block.len() as u32
}

/// The last compression of a chunk of at most 1,024 bytes.
#[inline]
pub(crate) fn chunk(single: &Single, data: &[u8], counter: u64, mode: &Mode) -> Node {
    debug_assert!(data.len() <= CHUNK_LEN);
    // The last block is a full one where the length allows it.
    let whole = data.len().saturating_sub(1) / BLOCK_LEN;
    let (head, tail) = data.split_at(whole * BLOCK_LEN);
    let mut node = Node {
        cv: mode.key,
        words: [0; 16],
        counter,
        length: length_of(tail),
        flags: mode.flags | flag::CHUNK_START | flag::CHUNK_END,
    };
    if whole > 0 {
        let (blocks, _) = head.as_chunks();
        (single.absorb)(&mut node.cv, blocks, counter, mode.flags, flag::CHUNK_START);
        node.flags = mode.flags | flag::CHUNK_END;
    }
    fill_words(&mut node.words, tail);
    node
}

/// The bytes of the left subtree of a message of `len` bytes, which is more
/// than one chunk: the most whole chunks whose number is a power of two and
/// that leave at least one byte to the right.
#[inline]
pub(crate) const fn left_len(len: u64) -> u64 {
    let chunk = CHUNK_LEN as u64;
    chunk << ((len - 1) / chunk).ilog2()
}

/// The point that splits `data`, which is more than one chunk.
#[inline]
pub(crate) fn split(data: &[u8]) -> (&[u8], &[u8]) {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "below the length of a slice"
    )]
    let left = left_len(data.len() as u64) as usize;
    data.split_at(left)
}

/// The lanes that take the whole subtree over `data`, if the path has any and
/// they gain.
#[inline]
fn lanes<'kernel>(kernel: &'kernel Kernel, data: &[u8]) -> Option<&'kernel Lanes> {
    let lanes = kernel.lanes.as_ref()?;
    lanes.take(data.len()).then_some(lanes)
}

/// The last compression of the subtree over `data`, whose first chunk has the
/// number `counter`.
pub(crate) fn subtree(kernel: &Kernel, data: &[u8], counter: u64, mode: &Mode) -> Node {
    if data.len() <= CHUNK_LEN {
        return chunk(&kernel.single, data, counter, mode);
    }
    if let Some(lanes) = lanes(kernel, data) {
        return Node::above((lanes.tree)(data, counter, mode, None), mode);
    }
    let (left, right) = split(data);
    let middle = counter + (left.len() / CHUNK_LEN) as u64;
    Node::parent(
        &chaining(kernel, left, counter, mode),
        &chaining(kernel, right, middle, mode),
        mode,
    )
}

/// The chaining value of the subtree over `data`. In lanes its last compression
/// takes less time than alone.
pub(crate) fn chaining(kernel: &Kernel, data: &[u8], counter: u64, mode: &Mode) -> Words {
    match lanes(kernel, data) {
        Some(lanes) => first_half(&(lanes.tree)(data, counter, mode, Some(0))),
        None => subtree(kernel, data, counter, mode).chaining(kernel),
    }
}

/// The digest of `data`.
#[inline]
pub(crate) fn hash_on(kernel: &Kernel, data: &[u8], mode: &Mode) -> Hash {
    if data.len() > BLOCK_LEN {
        return hash_blocks(kernel, data, mode);
    }
    // One compression, without a node for its inputs.
    let mut words = [0; 16];
    fill_words(&mut words, data);
    let flags = mode.flags | flag::CHUNK_START | flag::CHUNK_END | flag::ROOT;
    Hash(cv_bytes(&(kernel.single.compress)(
        &mode.key,
        &words,
        0,
        length_of(data),
        flags,
    )))
}

/// The digest of more than one block.
fn hash_blocks(kernel: &Kernel, data: &[u8], mode: &Mode) -> Hash {
    if data.len() <= CHUNK_LEN {
        return chunk(&kernel.single, data, 0, mode).root(kernel);
    }
    match lanes(kernel, data) {
        Some(lanes) => {
            let root = (lanes.tree)(data, 0, mode, Some(flag::ROOT));
            Hash(cv_bytes(&first_half(&root)))
        }
        None => subtree(kernel, data, 0, mode).root(kernel),
    }
}

/// A BLAKE3 digest of 32 bytes: the first 32 bytes of the output.
///
/// `==` compares like an array and may stop at the first difference. A caller
/// that checks a keyed hash against one an attacker chose compares the bytes in
/// constant time.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Hash(pub(crate) [u8; 32]);

impl Hash {
    /// Zero bytes, to initialize the output of a batch. This is not the digest
    /// of the empty message.
    pub const ZERO: Self = Self([0; 32]);

    /// The bytes of the digest.
    #[inline]
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

/// Shows the digest as lowercase hexadecimal digits.
impl fmt::Debug for Hash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Hash(")?;
        for byte in self.0 {
            write!(f, "{byte:02x}")?;
        }
        f.write_str(")")
    }
}

impl From<Hash> for [u8; 32] {
    fn from(hash: Hash) -> Self {
        hash.0
    }
}

/// The BLAKE3 digest of `data`.
///
/// ```
/// let digest = thin_rust_blake3::hash(b"abc");
/// assert_eq!(digest.as_bytes()[..4], [0x64, 0x37, 0xb3, 0xac]);
/// ```
#[inline]
#[must_use]
pub fn hash(data: &[u8]) -> Hash {
    hash_on(Blake3Backend::selected_kernel(), data, &HASH)
}

/// The BLAKE3 digest of `data` under a key of 32 bytes. It authenticates the
/// bytes to whoever has the key.
///
/// The key must be uniform, such as 32 random bytes or the output of
/// [`derive_key`]. A password is not a key.
#[must_use]
pub fn keyed_hash(key: &[u8; 32], data: &[u8]) -> Hash {
    hash_on(Blake3Backend::selected_kernel(), data, &Mode::keyed(key))
}

/// Derives a key of 32 bytes from key material for the use that `context`
/// names.
///
/// Write the context into the program and make it unique to the application and
/// the purpose, such as `"example.com 2026-01-01 session tokens v1"`. It is not
/// a salt and holds no input. The material may be of any length and has the
/// entropy that the key needs. A password is not key material: BLAKE3 is fast,
/// so an attacker tries many.
///
/// Every call hashes the context again. [`DeriveKeyContext`](crate::DeriveKeyContext)
/// hashes it once.
#[must_use]
pub fn derive_key(context: &str, key_material: &[u8]) -> [u8; 32] {
    let kernel = Blake3Backend::selected_kernel();
    hash_on(kernel, key_material, &Mode::derive_key(kernel, context)).0
}

/// Fills `out` with the BLAKE3 output of `data`, whatever its length.
///
/// The first 32 bytes are those of [`hash`]. A shorter output is a prefix of a
/// longer one, so give each use of one message its own context instead.
///
/// ```
/// let mut out = [0; 100];
/// thin_rust_blake3::hash_xof(b"abc", &mut out);
/// assert_eq!(out[..32], *thin_rust_blake3::hash(b"abc").as_bytes());
/// ```
pub fn hash_xof(data: &[u8], out: &mut [u8]) {
    fill(Blake3Backend::selected_kernel(), data, &HASH, out);
}

/// Fills `out` with the BLAKE3 output of `data` under a key. The first 32 bytes
/// are those of [`keyed_hash`].
pub fn keyed_hash_xof(key: &[u8; 32], data: &[u8], out: &mut [u8]) {
    let kernel = Blake3Backend::selected_kernel();
    fill(kernel, data, &Mode::keyed(key), out);
}

/// Fills `out` with key bytes derived from key material under `context`. The
/// first 32 bytes are those of [`derive_key`].
pub fn derive_key_xof(context: &str, key_material: &[u8], out: &mut [u8]) {
    let kernel = Blake3Backend::selected_kernel();
    fill(
        kernel,
        key_material,
        &Mode::derive_key(kernel, context),
        out,
    );
}

fn fill(kernel: &'static Kernel, data: &[u8], mode: &Mode, out: &mut [u8]) {
    // The digest needs no reader.
    if out.len() <= size_of::<Hash>() {
        out.copy_from_slice(&hash_on(kernel, data, mode).0[..out.len()]);
        return;
    }
    OutputReader::new(subtree(kernel, data, 0, mode), kernel).fill(out);
}

#[cfg(test)]
mod tests {
    use super::fill_words;
    use crate::portable::words;

    /// Every path reads its last block here, so no comparison of paths sees a
    /// wrong byte. The official vectors hold few of these lengths.
    #[test]
    fn a_last_block_of_every_length_is_filled_up_with_zeros() {
        let bytes: [u8; 64] = core::array::from_fn(|at| 0xff - at.to_le_bytes()[0]);
        for len in 0..=64 {
            let mut padded = [0; 64];
            padded[..len].copy_from_slice(&bytes[..len]);
            let mut filled = [0; 16];
            fill_words(&mut filled, &bytes[..len]);
            assert_eq!(filled, words(&padded), "{len} bytes");
        }
    }
}
