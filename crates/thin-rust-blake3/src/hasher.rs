// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The streaming state.

use core::fmt;

use crate::kernel::Kernel;
use crate::portable::{CHUNK_LEN, Words};
use crate::secret::wipe;
use crate::tree::{Mode, Node, chaining, hash_on, is_secret, subtree};
use crate::{Blake3Backend, Hash, OutputReader};

/// The subtrees on the way to one chunk at most, in a message below 2^64
/// bytes, which has fewer than 2^54 chunks.
const DEPTH: usize = 54;

/// A streaming hasher for files and other long messages, with a buffer of
/// 16 KiB. It gathers short parts until they fill the lanes of any path.
pub type Hasher = Streaming<16384>;

/// A streaming hasher for short records, with a buffer of 1 KiB. A long message
/// in short parts runs one chunk at a time here, so give it to [`Hasher`].
pub type RecordHasher = Streaming<1024>;

/// BLAKE3 over a message in parts. [`Hasher`] and [`RecordHasher`] name its two
/// sizes.
///
/// `BUFFER` is the number of bytes it gathers before it hashes them, 1,024 or
/// 16,384. Another number does not compile. It changes the speed and the size
/// of the value and never the output. However the message is split over calls
/// of [`update`](Self::update), the output is that of the one-shot functions.
///
/// [`finalize`](Self::finalize) leaves the state as it was, so a caller can take
/// the digest of a prefix and go on. A clone goes on alone. No method allocates.
/// With the `std` feature the hasher implements [`std::io::Write`].
///
/// A hasher with a key, or with key material, overwrites the key, the buffered
/// bytes and the chaining values it holds on drop. One without does not.
///
/// ```
/// use thin_rust_blake3::{Hasher, hash};
///
/// let mut hasher = Hasher::new();
/// hasher.update(b"a").update(b"bc");
/// assert_eq!(hasher.finalize(), hash(b"abc"));
/// hasher.update(b"d");
/// assert_eq!(hasher.finalize(), hash(b"abcd"));
/// ```
#[derive(Clone)]
pub struct Streaming<const BUFFER: usize> {
    kernel: &'static Kernel,
    mode: Mode,
    /// The bytes of the message so far.
    length: u64,
    /// The chunks of the message that are in `stack`.
    chunks: u64,
    /// The bytes in `buffer`.
    filled: usize,
    /// The chaining values in `stack`.
    depth: usize,
    /// The height of the whole subtree in `pending`, if there is one. It waits
    /// there because it is the root if nothing follows.
    height: Option<u32>,
    pending: Node,
    /// The most bytes and chaining values held since the last overwrite.
    used: (usize, usize),
    /// The chaining values of whole subtrees, the greatest first.
    stack: [Words; DEPTH],
    buffer: Buffer<BUFFER>,
}

/// Bytes that start at a cache line, so that no vector of a block crosses one
/// and a new hasher is filled with zeros at full speed.
#[derive(Clone)]
#[repr(align(64))]
struct Buffer<const LEN: usize>([u8; LEN]);

impl<const BUFFER: usize> Streaming<BUFFER> {
    /// A hasher of the empty message, as [`hash`](crate::hash) hashes it.
    #[must_use]
    pub fn new() -> Self {
        Self::on(Blake3Backend::selected_kernel(), Mode::unkeyed(0))
    }

    /// A hasher under a key, as [`keyed_hash`](crate::keyed_hash) hashes.
    #[must_use]
    pub fn new_keyed(key: &[u8; 32]) -> Self {
        Self::on(Blake3Backend::selected_kernel(), Mode::keyed(key))
    }

    /// A hasher that takes key material, as [`derive_key`](crate::derive_key)
    /// does. That function states what a context is.
    #[must_use]
    pub fn new_derive_key(context: &str) -> Self {
        let kernel = Blake3Backend::selected_kernel();
        Self::on(kernel, Mode::derive_key(kernel, context))
    }

    pub(crate) fn on(kernel: &'static Kernel, mode: Mode) -> Self {
        const {
            assert!(
                BUFFER == 1024 || BUFFER == 16384,
                "the buffer has 1024 or 16384 bytes"
            );
        }
        // Each large part is a constant. The compiler then writes it once, where
        // the hasher ends up. A part made here is built apart and copied there.
        Self {
            kernel,
            mode,
            length: 0,
            chunks: 0,
            filled: 0,
            depth: 0,
            height: None,
            pending: const { Node::EMPTY },
            used: (0, 0),
            stack: const { [[0; 8]; DEPTH] },
            buffer: const { Buffer([0; BUFFER]) },
        }
    }

    /// Adds a whole subtree of 2^`height` chunks and joins it with those of its
    /// size.
    fn push(&mut self, mut cv: Words, height: u32) {
        self.chunks += 1 << height;
        let mut count = self.chunks >> height;
        while count.is_multiple_of(2) {
            self.depth -= 1;
            cv = Node::parent(&self.stack[self.depth], &cv, &self.mode).chaining(self.kernel);
            count /= 2;
        }
        self.stack[self.depth] = cv;
        self.depth += 1;
        self.used.1 = self.used.1.max(self.depth);
    }

    /// Adds the next bytes of the message.
    ///
    /// Whole subtrees are read where they lie. Only what is left after the last
    /// one is copied.
    ///
    /// # Panics
    ///
    /// When the message would have more than 2^64 - 1 bytes. The state has not
    /// changed then. [`try_update`](Self::try_update) refuses instead.
    pub fn update(&mut self, data: &[u8]) -> &mut Self {
        let (length, too_long) = self.length.overflowing_add(data.len() as u64);
        assert!(!too_long, "a message of BLAKE3 has at most 2^64 - 1 bytes");
        self.length = length;
        let mut data = data;
        if data.is_empty() {
            return self;
        }
        if let Some(height) = self.height.take() {
            self.push(self.pending.chaining(self.kernel), height);
        }
        if self.filled > 0 {
            let (head, rest) = data.split_at(data.len().min(BUFFER - self.filled));
            self.keep(head);
            data = rest;
            if data.is_empty() {
                return self;
            }
            self.push(
                chaining(self.kernel, &self.buffer.0, self.chunks, &self.mode),
                (BUFFER / CHUNK_LEN).ilog2(),
            );
            self.filled = 0;
        }
        while data.len() >= BUFFER {
            // The greatest whole subtree that starts at this chunk.
            let height = (data.len() / CHUNK_LEN)
                .ilog2()
                .min(self.chunks.trailing_zeros());
            let (now, rest) = data.split_at(CHUNK_LEN << height);
            if rest.is_empty() {
                self.pending = self.subtree(now);
                self.height = Some(height);
                return self;
            }
            self.push(chaining(self.kernel, now, self.chunks, &self.mode), height);
            data = rest;
        }
        self.keep(data);
        self
    }

    #[inline]
    fn keep(&mut self, data: &[u8]) {
        let end = self.filled + data.len();
        self.buffer.0[self.filled..end].copy_from_slice(data);
        self.filled = end;
        self.used.0 = self.used.0.max(end);
    }

    /// The top of the subtree over `data`, which follows the stacked chunks.
    #[inline]
    fn subtree(&self, data: &[u8]) -> Node {
        subtree(self.kernel, data, self.chunks, &self.mode)
    }

    /// Adds the next bytes of the message in steps that `checkpoint` admits.
    ///
    /// The bytes go in extents of at most `BUFFER` bytes. `checkpoint` is given
    /// the length of each one before it is hashed, and stops the call with an
    /// error of its own. Each extent takes at most 54 compressions beside those
    /// of its bytes.
    ///
    /// # Errors
    ///
    /// - [`UpdateError::LengthOverflow`] when the message would have more than
    ///   2^64 - 1 bytes. No byte was added and `checkpoint` was not called.
    /// - [`UpdateError::Progress`] with the error of `checkpoint`. The extents
    ///   admitted before it are part of the message. A caller that needs all or
    ///   nothing drops the hasher.
    ///
    /// ```
    /// use thin_rust_blake3::{RecordHasher, UpdateError, hash};
    ///
    /// let mut hasher = RecordHasher::new();
    /// assert!(hasher.try_update(b"record", |_| Ok::<_, ()>(())).is_ok());
    /// let stopped = hasher.try_update(b"tail", |_| Err("stopped"));
    /// assert!(matches!(stopped, Err(UpdateError::Progress("stopped"))));
    /// assert_eq!(hasher.finalize(), hash(b"record"));
    /// ```
    pub fn try_update<E>(
        &mut self,
        data: &[u8],
        mut checkpoint: impl FnMut(u64) -> Result<(), E>,
    ) -> Result<&mut Self, UpdateError<E>> {
        if self.length.checked_add(data.len() as u64).is_none() {
            return Err(UpdateError::LengthOverflow {
                before: self.length,
                added: data.len(),
            });
        }
        for extent in data.chunks(BUFFER) {
            checkpoint(extent.len() as u64).map_err(UpdateError::Progress)?;
            self.update(extent);
        }
        Ok(self)
    }

    /// [`finalize`](Self::finalize) once `checkpoint` admits its work: the
    /// buffered bytes, and 64 bytes for the last compression and for each one
    /// that joins a subtree.
    ///
    /// # Errors
    ///
    /// The error of `checkpoint`. The state is the same after a refusal and
    /// after a digest.
    pub fn try_finalize<E>(
        &self,
        mut checkpoint: impl FnMut(u64) -> Result<(), E>,
    ) -> Result<Hash, E> {
        checkpoint(self.filled as u64 + (self.depth as u64 + 1) * 64)?;
        Ok(self.finalize())
    }

    /// Starts a new message in the same mode, under the same key or context.
    ///
    /// The bytes of the message before stay in the storage. Where the hasher
    /// overwrites them, it does so on drop.
    pub const fn reset(&mut self) {
        self.length = 0;
        self.chunks = 0;
        self.filled = 0;
        self.depth = 0;
        self.height = None;
    }

    /// The digest of the message so far: the first 32 bytes of its output.
    #[must_use]
    pub fn finalize(&self) -> Hash {
        if self.chunks == 0 && self.height.is_none() {
            return hash_on(self.kernel, &self.buffer.0[..self.filled], &self.mode);
        }
        self.root().root(self.kernel)
    }

    /// The output of the message so far, of any length.
    #[must_use]
    pub fn finalize_xof(&self) -> OutputReader {
        OutputReader::new(self.root(), self.kernel)
    }

    /// The last compression of the message so far.
    fn root(&self) -> Node {
        let mut node = if self.height.is_some() {
            self.pending
        } else {
            self.subtree(&self.buffer.0[..self.filled])
        };
        for left in self.stack[..self.depth].iter().rev() {
            node = Node::parent(left, &node.chaining(self.kernel), &self.mode);
        }
        node
    }

    /// Overwrites the message bytes and the chaining values.
    fn wipe(&mut self) {
        wipe(&mut self.buffer.0[..self.used.0]);
        wipe(&mut self.stack[..self.used.1]);
        if self.pending.length != 0 {
            wipe(core::slice::from_mut(&mut self.pending));
        }
        self.used = (0, 0);
    }
}

impl<const BUFFER: usize> Drop for Streaming<BUFFER> {
    fn drop(&mut self) {
        if is_secret(self.mode.flags) {
            self.wipe();
        }
    }
}

impl<const BUFFER: usize> Default for Streaming<BUFFER> {
    fn default() -> Self {
        Self::new()
    }
}

/// Shows the length of the message alone, so that no secret reaches a log.
impl<const BUFFER: usize> fmt::Debug for Streaming<BUFFER> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Streaming")
            .field("length", &self.length)
            .finish_non_exhaustive()
    }
}

/// Every write adds all its bytes. One that would make the message too long is
/// refused with [`InvalidInput`](std::io::ErrorKind::InvalidInput) and changes
/// nothing. A flush does nothing.
#[cfg(feature = "std")]
impl<const BUFFER: usize> std::io::Write for Streaming<BUFFER> {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        if self.length.checked_add(data.len() as u64).is_none() {
            return Err(std::io::ErrorKind::InvalidInput.into());
        }
        self.update(data);
        Ok(data.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Why [`Streaming::try_update`] stopped.
///
/// Structured inspection reports the code `blake3-length-overflow` with the
/// fields `before` and `added`, or `blake3-progress` with the field `cause`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateError<E> {
    /// The message would have more than 2^64 - 1 bytes.
    LengthOverflow {
        /// The bytes of the message before the call.
        before: u64,
        /// The bytes that the call was to add.
        added: usize,
    },
    /// The error of the caller's checkpoint, unchanged.
    Progress(E),
}

impl<E: fmt::Display> fmt::Display for UpdateError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::LengthOverflow { before, added } => {
                write!(f, "BLAKE3 input length overflow: {before} + {added} bytes")
            }
            Self::Progress(cause) => cause.fmt(f),
        }
    }
}

impl<E: core::error::Error + 'static> core::error::Error for UpdateError<E> {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::LengthOverflow { .. } => None,
            Self::Progress(cause) => Some(cause),
        }
    }
}

impl<E: thin_rust_error::StructuredError> thin_rust_error::StructuredError for UpdateError<E> {
    thin_rust_error::error_visit! {
        LengthOverflow { before, added } => "blake3-length-overflow" {
            "before" => Unsigned(u128::from(*before)), "added" => Unsigned(*added as u128)
        },
        Progress(cause) => "blake3-progress" { "cause" => Cause(cause) },
    }
}
