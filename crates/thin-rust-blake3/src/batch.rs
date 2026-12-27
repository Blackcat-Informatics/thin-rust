// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Independent messages hashed together, and a context for many derivations.

use core::fmt;

use crate::kernel::{self, Kernel, Lanes};
use crate::portable::{BLOCK_LEN, CHUNK_LEN};
use crate::subtree::{ChainingValue, aligned, merged, subtree_value};
use crate::tree::{HASH, Mode, hash_on};
use crate::{Blake3Backend, Hash, Streaming};

/// The bytes of the longest message that a batch takes. The one-shot and the
/// streaming functions take longer ones, and run them in lanes on their own.
pub const MAX_BATCH_MESSAGE: usize = 4 * CHUNK_LEN;

/// Hashes independent messages, as [`hash`](crate::hash) does each, and writes
/// the digests in the order of the messages.
///
/// Every message goes in whole. A caller that frames a message, with a domain
/// or lengths, does so in its own buffer. An empty batch is valid.
///
/// The messages of a group share the lanes of the
/// [selected](Blake3Backend::selected) path: sixteen, eight or four messages in
/// the order they came. A group takes the time of its longest message, so keep
/// messages of like length together. A group too small to gain from the lanes
/// runs one message after the other.
///
/// # Errors
///
/// - [`BatchError::OutputCount`] when `out` has not one slot for each message.
/// - [`BatchError::MessageLength`] for the first message longer than
///   [`MAX_BATCH_MESSAGE`].
///
/// `out` has not changed after a refusal.
///
/// ```
/// use thin_rust_blake3::{Hash, hash, hash_batch};
///
/// let mut out = [Hash::ZERO; 2];
/// hash_batch(&[b"abc", b""], &mut out)?;
/// assert_eq!(out, [hash(b"abc"), hash(b"")]);
/// # Ok::<(), thin_rust_blake3::BatchError>(())
/// ```
pub fn hash_batch(inputs: &[&[u8]], out: &mut [Hash]) -> Result<(), BatchError> {
    batch(inputs, out, &HASH)
}

/// [`hash_batch`] under one key, as [`keyed_hash`](crate::keyed_hash) hashes
/// each message.
///
/// # Errors
///
/// As [`hash_batch`].
pub fn keyed_hash_batch(
    key: &[u8; 32],
    inputs: &[&[u8]],
    out: &mut [Hash],
) -> Result<(), BatchError> {
    batch(inputs, out, &Mode::keyed(key))
}

/// The key derivation of [`derive_key`](crate::derive_key) with its context
/// hashed once, for many derivations.
///
/// It also gives the nodes of the tree over key material, with the rules of
/// [`subtree_chaining_value`](crate::subtree_chaining_value). The key it holds
/// comes from the context alone. It is overwritten on drop all the same.
///
/// ```
/// use thin_rust_blake3::{DeriveKeyContext, derive_key};
///
/// const CONTEXT: &str = "example.com 2026-01-01 session tokens v1";
/// let context = DeriveKeyContext::new(CONTEXT);
/// assert_eq!(context.derive(b"material"), derive_key(CONTEXT, b"material"));
/// ```
#[derive(Clone)]
pub struct DeriveKeyContext(Mode);

impl DeriveKeyContext {
    /// Hashes the context. [`derive_key`](crate::derive_key) states what a
    /// context is.
    #[must_use]
    pub fn new(context: &str) -> Self {
        Self(Mode::derive_key(Blake3Backend::selected_kernel(), context))
    }

    /// The 32 key bytes derived from `material`.
    #[inline]
    #[must_use]
    pub fn derive(&self, material: &[u8]) -> [u8; 32] {
        hash_on(Blake3Backend::selected_kernel(), material, &self.0).0
    }

    /// Starts a stream of key material under this prepared context.
    /// Choose [`RecordHasher`](crate::RecordHasher) or [`Hasher`](crate::Hasher)
    /// for the result. The stream holds its own key and can outlive the
    /// context. Reset keeps the same context.
    #[inline]
    #[must_use]
    pub fn streaming<const BUFFER: usize>(&self) -> Streaming<BUFFER> {
        Streaming::on(Blake3Backend::selected_kernel(), self.0.clone())
    }

    /// Derives 32 bytes from each of several materials, as [`hash_batch`]
    /// hashes messages.
    ///
    /// # Errors
    ///
    /// As [`hash_batch`].
    pub fn derive_batch(&self, inputs: &[&[u8]], out: &mut [Hash]) -> Result<(), BatchError> {
        batch(inputs, out, &self.0)
    }

    /// The chaining value of the subtree over `material`, which starts `offset`
    /// bytes into the whole key material. `None` where
    /// [`subtree_chaining_value`](crate::subtree_chaining_value) panics: for no
    /// bytes, and for an offset at which no such subtree starts.
    #[must_use]
    pub fn subtree_chaining_value(&self, material: &[u8], offset: u64) -> Option<ChainingValue> {
        aligned(material, offset).then(|| subtree_value(material, offset, &self.0))
    }

    /// The chaining value of the node above two neighbours, which is not the
    /// root.
    #[must_use]
    pub fn merge_subtrees_non_root(
        &self,
        left: &ChainingValue,
        right: &ChainingValue,
    ) -> ChainingValue {
        let kernel = Blake3Backend::selected_kernel();
        crate::tree::cv_bytes(&merged(left, right, &self.0).chaining(kernel))
    }

    /// The bytes that [`derive`](Self::derive) gives for a material whose two
    /// top subtrees have these chaining values. A material of at most one chunk
    /// has no subtrees.
    #[must_use]
    pub fn merge_subtrees_root(&self, left: &ChainingValue, right: &ChainingValue) -> Hash {
        merged(left, right, &self.0).root(Blake3Backend::selected_kernel())
    }
}

/// Shows the name alone.
impl fmt::Debug for DeriveKeyContext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DeriveKeyContext").finish_non_exhaustive()
    }
}

impl Blake3Backend {
    /// [`hash_batch`] on this path. `None` when this build and processor cannot
    /// run it. Every group runs in the lanes, however few messages it has.
    ///
    /// # Errors
    ///
    /// As [`hash_batch`].
    pub fn hash_batch(self, inputs: &[&[u8]], out: &mut [Hash]) -> Option<Result<(), BatchError>> {
        kernel::kernel(self).map(|kernel| batch_on(kernel, inputs, out, &HASH, |_, _| true))
    }

    /// [`keyed_hash_batch`] on this path, as [`hash_batch`](Self::hash_batch).
    ///
    /// # Errors
    ///
    /// As [`hash_batch`].
    pub fn keyed_hash_batch(
        self,
        key: &[u8; 32],
        inputs: &[&[u8]],
        out: &mut [Hash],
    ) -> Option<Result<(), BatchError>> {
        let mode = Mode::keyed(key);
        kernel::kernel(self).map(|kernel| batch_on(kernel, inputs, out, &mode, |_, _| true))
    }

    /// [`DeriveKeyContext::derive_batch`] on this path, as
    /// [`hash_batch`](Self::hash_batch).
    ///
    /// # Errors
    ///
    /// As [`hash_batch`].
    pub fn derive_key_batch(
        self,
        context: &DeriveKeyContext,
        inputs: &[&[u8]],
        out: &mut [Hash],
    ) -> Option<Result<(), BatchError>> {
        kernel::kernel(self).map(|kernel| batch_on(kernel, inputs, out, &context.0, |_, _| true))
    }
}

fn batch(inputs: &[&[u8]], out: &mut [Hash], mode: &Mode) -> Result<(), BatchError> {
    batch_on(
        Blake3Backend::selected_kernel(),
        inputs,
        out,
        mode,
        lanes_pay,
    )
}

/// Whether the messages of a group are faster in lanes than one after the
/// other.
///
/// The unit is one block compressed alone. A message that has the lanes to
/// itself spreads its chunks over them and costs about the same at any length.
/// The group costs some units for each block of its longest message and a few
/// more.
fn lanes_pay(lanes: &Lanes, group: &[&[u8]]) -> bool {
    let (mut alone, mut longest) = (0, 0);
    for message in group {
        let blocks = message.len().div_ceil(BLOCK_LEN).max(1);
        alone += if lanes.take(message.len()) {
            lanes.cost.message
        } else {
            blocks
        };
        longest = longest.max(blocks);
    }
    4 * alone >= lanes.group(longest)
}

fn batch_on(
    kernel: &Kernel,
    inputs: &[&[u8]],
    out: &mut [Hash],
    mode: &Mode,
    in_lanes: fn(&Lanes, &[&[u8]]) -> bool,
) -> Result<(), BatchError> {
    if out.len() != inputs.len() {
        return Err(BatchError::OutputCount {
            messages: inputs.len(),
            slots: out.len(),
        });
    }
    if let Some((index, input)) = inputs
        .iter()
        .enumerate()
        .find(|(_, input)| input.len() > MAX_BATCH_MESSAGE)
    {
        return Err(BatchError::MessageLength {
            index,
            bytes: input.len(),
        });
    }
    let width = kernel.lanes.as_ref().map_or(1, |lanes| lanes.width);
    for (group, out) in inputs.chunks(width).zip(out.chunks_mut(width)) {
        match &kernel.lanes {
            Some(lanes) if in_lanes(lanes, group) => (lanes.messages)(group, out, mode),
            _ => {
                for (input, out) in group.iter().zip(out) {
                    *out = hash_on(kernel, input, mode);
                }
            }
        }
    }
    Ok(())
}

/// Why a batch was refused. No digest was written.
///
/// Structured inspection reports the code `blake3-batch-output-count` with the
/// fields `messages` and `slots`, or `blake3-batch-message-length` with the
/// fields `index` and `bytes`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum BatchError {
    /// The output has not one slot for each message.
    OutputCount {
        /// The number of messages.
        messages: usize,
        /// The number of slots.
        slots: usize,
    },
    /// A message is longer than [`MAX_BATCH_MESSAGE`].
    MessageLength {
        /// The place of the message, from zero.
        index: usize,
        /// Its length in bytes.
        bytes: usize,
    },
}

impl fmt::Display for BatchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OutputCount { messages, slots } => write!(
                f,
                "BLAKE3 batch has {messages} messages and {slots} output slots"
            ),
            Self::MessageLength { index, bytes } => write!(
                f,
                "BLAKE3 batch message {index} has {bytes} bytes, limit {MAX_BATCH_MESSAGE}"
            ),
        }
    }
}

impl core::error::Error for BatchError {}

impl thin_rust_error::StructuredError for BatchError {
    thin_rust_error::error_visit! {
        OutputCount { messages, slots } => "blake3-batch-output-count" {
            "messages" => Unsigned(*messages as u128), "slots" => Unsigned(*slots as u128)
        },
        MessageLength { index, bytes } => "blake3-batch-message-length" {
            "index" => Unsigned(*index as u128), "bytes" => Unsigned(*bytes as u128)
        },
    }
}
