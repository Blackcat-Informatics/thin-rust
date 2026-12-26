// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Independent short SHA-256 messages, hashed together.

use core::fmt;

use thin_rust_block::{SecretBytes, length_block, pad};

use crate::Sha256BatchBackend;
use crate::kernel::Sha256Blocks;
use crate::portable::IV256;

pub(crate) const LANES: usize = 16;
/// The room of one message with its padding, in bytes.
pub(crate) const LANE_LEN: usize = 512;
const LANES_LEN: usize = LANES * LANE_LEN;

/// The padded messages, each at the start of its lane.
pub(crate) type Lanes = [u8; LANES_LEN];
/// The digest of each lane.
pub(crate) type Digests = [[u8; 32]; LANES];

/// Up to sixteen independent short SHA-256 messages, hashed together and
/// returned in the order they came.
///
/// The digests are those of [`Sha256::digest`](crate::Sha256::digest). The
/// messages are held inline, in a value of a little more than 8 KiB, and no
/// method allocates. They are overwritten on drop. Reuse one batch for many
/// rounds.
///
/// ```
/// use thin_rust_sha2::{PushError, Sha256, Sha256Batch};
///
/// let mut batch = Sha256Batch::new();
/// batch.push([b"a".as_slice(), b"bc"])?;
/// batch.push([b"".as_slice()])?;
/// // No batch takes this one: the caller hashes it alone.
/// let long = [0; Sha256Batch::MAX_INPUT_LEN + 1];
/// let limit = Sha256Batch::MAX_INPUT_LEN;
/// assert_eq!(batch.push([long.as_slice()]), Err(PushError::TooLong { limit }));
///
/// let (digests, count) = batch.finish_reset();
/// assert_eq!(digests[..count], [Sha256::digest(b"abc"), Sha256::digest(b"")]);
/// # Ok::<(), PushError>(())
/// ```
pub struct Sha256Batch {
    lanes: SecretBytes<LANES_LEN>,
    /// The blocks of each accepted message with its padding, zero past them.
    blocks: [u8; LANES],
    count: usize,
}

impl Sha256Batch {
    /// The number of messages a batch takes between two calls that empty it.
    pub const CAPACITY: usize = LANES;

    /// The length in bytes of the longest message a batch takes.
    pub const MAX_INPUT_LEN: usize = LANE_LEN - 9;

    /// An empty batch.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            lanes: SecretBytes::new(),
            blocks: [0; LANES],
            count: 0,
        }
    }

    /// Whether this build and processor hash the messages of a full batch in
    /// parallel. Without that a batch gains nothing over
    /// [`Sha256::digest`](crate::Sha256::digest) and costs a copy.
    #[must_use]
    pub fn is_parallel() -> bool {
        !matches!(
            Sha256BatchBackend::selected(),
            Sha256BatchBackend::Serial | Sha256BatchBackend::Portable
        )
    }

    /// The number of messages the batch holds.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.count
    }

    /// Whether the batch holds no message.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// Whether the batch holds [`CAPACITY`](Self::CAPACITY) messages and takes
    /// no other until it is emptied.
    #[must_use]
    pub const fn is_full(&self) -> bool {
        self.count == LANES
    }

    /// Adds one message, given as the parts that make it up in order.
    ///
    /// # Errors
    ///
    /// The accepted messages are unchanged by a refusal.
    ///
    /// - [`PushError::Full`] when the batch [is full](Self::is_full), whatever
    ///   the length of the message.
    /// - [`PushError::TooLong`] when the batch has room and the message is
    ///   longer than [`MAX_INPUT_LEN`](Self::MAX_INPUT_LEN).
    pub fn push<'a>(&mut self, parts: impl IntoIterator<Item = &'a [u8]>) -> Result<(), PushError> {
        if self.is_full() {
            return Err(PushError::Full { limit: LANES });
        }
        let start = self.count * LANE_LEN;
        let lane = &mut self.lanes[start..start + LANE_LEN];
        let mut filled = 0;
        for part in parts {
            if part.len() > Self::MAX_INPUT_LEN - filled {
                return Err(PushError::TooLong {
                    limit: Self::MAX_INPUT_LEN,
                });
            }
            lane[filled..filled + part.len()].copy_from_slice(part);
            filled += part.len();
        }
        let length = (filled as u64 * 8).to_be_bytes();
        let last = filled / 64;
        let (blocks, _) = lane.as_chunks_mut::<64>();
        let mut used = last + 1;
        if pad(&mut blocks[last], filled % 64, &length) {
            length_block(&mut blocks[used], &length);
            used += 1;
        }
        #[expect(clippy::cast_possible_truncation, reason = "a lane holds eight blocks")]
        {
            self.blocks[self.count] = used as u8;
        }
        self.count += 1;
        Ok(())
    }

    /// The digests of the messages in the order they came, and their number.
    /// Entries past that number are not digests. The batch is empty after the
    /// call.
    ///
    /// A parallel path takes the time of its longest message whatever the
    /// others are. The messages take it when their blocks, padding included,
    /// number at least six times those of the longest message, or eight times
    /// in a build whose target has AVX. Where
    /// [`Sha256Backend::selected`](crate::Sha256Backend::selected) is the
    /// portable path, twice is enough. One message follows the other
    /// otherwise.
    pub fn finish_reset(&mut self) -> ([[u8; 32]; LANES], usize) {
        let path = Sha256BatchBackend::selected_for(&self.blocks);
        match self.finish_reset_with_backend(path) {
            Some(result) => result,
            None => unreachable!("the selected path is available"),
        }
    }

    /// [`finish_reset`](Self::finish_reset) on the named path. `None`, with
    /// the batch unchanged, when this build and processor cannot run it.
    pub fn finish_reset_with_backend(
        &mut self,
        backend: Sha256BatchBackend,
    ) -> Option<([[u8; 32]; LANES], usize)> {
        let digests = backend.run(&self.lanes, &self.blocks)?;
        self.blocks = [0; LANES];
        Some((digests, core::mem::take(&mut self.count)))
    }
}

/// The digests of the messages, one after the other.
pub(crate) fn one_by_one(compress: Sha256Blocks, lanes: &Lanes, blocks: &[u8; LANES]) -> Digests {
    let mut digests = [[0; 32]; LANES];
    let (messages, _) = lanes.as_chunks::<LANE_LEN>();
    for ((digest, message), used) in digests.iter_mut().zip(messages).zip(blocks) {
        if *used == 0 {
            break;
        }
        let mut state = IV256;
        compress(&mut state, &message[..64 * usize::from(*used)], &[]);
        for (bytes, word) in digest.as_chunks_mut::<4>().0.iter_mut().zip(state) {
            *bytes = word.to_be_bytes();
        }
    }
    digests
}

/// Why [`Sha256Batch::push`] refused a message.
///
/// It implements [`core::error::Error`] and not the structured error contract
/// of `thin-rust-error`, which keeps that crate out of the dependencies of
/// this one. Its fields are public. Making and showing a refusal allocates
/// nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum PushError {
    /// The batch holds as many messages as it can. It takes the message once
    /// it is emptied, unless the message is too long.
    Full {
        /// The number of messages a batch takes, [`Sha256Batch::CAPACITY`].
        limit: usize,
    },
    /// The message is longer than any batch takes. Hash it with
    /// [`Sha256::digest`](crate::Sha256::digest); a retry is refused again.
    TooLong {
        /// The length in bytes of the longest message a batch takes,
        /// [`Sha256Batch::MAX_INPUT_LEN`].
        limit: usize,
    },
}

impl fmt::Display for PushError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Full { limit } => write!(f, "the batch already holds {limit} messages"),
            Self::TooLong { limit } => write!(f, "the message is longer than {limit} bytes"),
        }
    }
}

impl core::error::Error for PushError {}

impl Default for Sha256Batch {
    fn default() -> Self {
        Self::new()
    }
}

/// Shows the name alone, so that no message byte reaches a log.
impl fmt::Debug for Sha256Batch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Sha256Batch").finish_non_exhaustive()
    }
}
