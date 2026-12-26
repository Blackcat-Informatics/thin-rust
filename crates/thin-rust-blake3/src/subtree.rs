// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The nodes of the tree, and a tree that the caller's workers hash.

use crate::kernel::Kernel;
use crate::portable::{CHUNK_LEN, words};
use crate::tree::{HASH, Mode, Node, chaining, cv_bytes, hash_on, left_len, split};
use crate::{Blake3Backend, Hash};

/// The chaining value of a node of the tree that is not the root, section 2.5
/// of the specification.
///
/// BLAKE3 is a tree over chunks of 1,024 bytes, and the digest is its root. The
/// chaining values are the nodes below it. With those of its siblings, a piece
/// of a message is shown to belong to a digest without the rest of the message.
pub type ChainingValue = [u8; 32];

/// The length in bytes of the left subtree of a message of `input_len` bytes:
/// the most whole chunks that are a power of two in number and leave at least
/// one byte to the right.
///
/// # Panics
///
/// When `input_len` is at most one chunk, 1,024 bytes. Such a message has no
/// subtrees.
#[must_use]
pub const fn left_subtree_len(input_len: u64) -> u64 {
    assert!(
        input_len > CHUNK_LEN as u64,
        "a message of at most one chunk has no subtrees"
    );
    left_len(input_len)
}

/// The chaining value of the subtree over `data`, which starts `input_offset`
/// bytes into its message.
///
/// `data` is a whole subtree, as [`left_subtree_len`] splits a message: a power
/// of two of whole chunks, or the end of the message with any length. The value
/// is never the digest of the message, even when `data` is all of it.
/// [`merge_subtrees_root`] and [`hash`](crate::hash) give the digest.
///
/// # Panics
///
/// When `data` is empty, or when `input_offset` is no multiple of the length of
/// `data` rounded up to a power of two of chunks. No message has a subtree
/// there.
#[must_use]
pub fn subtree_chaining_value(data: &[u8], input_offset: u64) -> ChainingValue {
    assert!(!data.is_empty(), "a subtree holds at least one byte");
    assert!(
        aligned(data, input_offset),
        "a subtree starts at a multiple of its own size"
    );
    subtree_value(data, input_offset, &HASH)
}

/// Whether a subtree over `data` starts at the offset. None is over no bytes.
pub(crate) const fn aligned(data: &[u8], offset: u64) -> bool {
    let chunk = CHUNK_LEN as u64;
    let chunks = (data.len() as u64).div_ceil(chunk);
    chunks > 0 && offset.is_multiple_of(chunks.next_power_of_two() * chunk)
}

pub(crate) fn subtree_value(data: &[u8], offset: u64, mode: &Mode) -> ChainingValue {
    let kernel = Blake3Backend::selected_kernel();
    cv_bytes(&chaining(kernel, data, offset / CHUNK_LEN as u64, mode))
}

pub(crate) fn merged(left: &ChainingValue, right: &ChainingValue, mode: &Mode) -> Node {
    Node::parent(&words(left), &words(right), mode)
}

/// The chaining value of the node above two neighbours, which is not the root.
#[must_use]
pub fn merge_subtrees_non_root(left: &ChainingValue, right: &ChainingValue) -> ChainingValue {
    let kernel = Blake3Backend::selected_kernel();
    cv_bytes(&merged(left, right, &HASH).chaining(kernel))
}

/// The digest of a message whose two top subtrees have these chaining values.
///
/// ```
/// use thin_rust_blake3::{hash, left_subtree_len, merge_subtrees_root, subtree_chaining_value};
///
/// let message = [7; 5000];
/// let middle = left_subtree_len(5000);
/// let (left, right) = message.split_at(4096);
/// assert_eq!(middle, 4096);
/// let digest = merge_subtrees_root(
///     &subtree_chaining_value(left, 0),
///     &subtree_chaining_value(right, middle),
/// );
/// assert_eq!(digest, hash(&message));
/// ```
#[must_use]
pub fn merge_subtrees_root(left: &ChainingValue, right: &ChainingValue) -> Hash {
    merged(left, right, &HASH).root(Blake3Backend::selected_kernel())
}

/// The caller's way to run two pieces of work, at once or one after the other.
///
/// This crate starts no thread. [`hash_with_join`] cuts a message into subtrees
/// and gives each pair to an implementation of this trait, which owns the
/// workers and decides where the two closures run. It must run both.
pub trait Join: Sync {
    /// Runs both closures and returns what they return, `left` first.
    fn join<A: Send, B: Send>(
        &self,
        left: impl FnOnce() -> A + Send,
        right: impl FnOnce() -> B + Send,
    ) -> (A, B);
}

/// [`hash`](crate::hash) with the subtrees of a long message on the caller's
/// workers.
///
/// A subtree of at least `minimum_parallel_bytes` is cut in two for
/// [`Join::join`], and a shorter one is hashed in one piece. A minimum below
/// two chunks counts as two chunks. The call recurses once for each cut, at
/// most 54 deep. Neither the minimum nor the order of the work changes the
/// digest.
///
/// A minimum of 256 KiB or more keeps every piece as long as the widest path
/// takes at once.
///
/// ```
/// use thin_rust_blake3::{Join, hash, hash_with_join};
///
/// struct Threads;
///
/// impl Join for Threads {
///     fn join<A: Send, B: Send>(
///         &self,
///         left: impl FnOnce() -> A + Send,
///         right: impl FnOnce() -> B + Send,
///     ) -> (A, B) {
///         std::thread::scope(|scope| {
///             let right = scope.spawn(right);
///             (left(), right.join().expect("the closure does not panic"))
///         })
///     }
/// }
///
/// let message = [7; 100_000];
/// assert_eq!(hash_with_join(&message, 1 << 16, &Threads), hash(&message));
/// ```
#[must_use]
pub fn hash_with_join(data: &[u8], minimum_parallel_bytes: usize, join: &impl Join) -> Hash {
    let kernel = Blake3Backend::selected_kernel();
    let minimum = minimum_parallel_bytes.max(2 * CHUNK_LEN);
    if data.len() < minimum {
        hash_on(kernel, data, &HASH)
    } else {
        joined(kernel, data, 0, minimum, join).root(kernel)
    }
}

/// The top of the subtree over `data`, at least `minimum` bytes, above its two
/// halves on the caller's workers.
fn joined(kernel: &Kernel, data: &[u8], counter: u64, minimum: usize, join: &impl Join) -> Node {
    let half = |data: &[u8], counter: u64| {
        if data.len() < minimum {
            chaining(kernel, data, counter, &HASH)
        } else {
            joined(kernel, data, counter, minimum, join).chaining(kernel)
        }
    };
    let (left, right) = split(data);
    let middle = counter + (left.len() / CHUNK_LEN) as u64;
    let (left, right) = join.join(|| half(left, counter), || half(right, middle));
    Node::parent(&left, &right, &HASH)
}
