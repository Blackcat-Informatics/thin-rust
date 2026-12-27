// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Output of any length.

use core::fmt;

use crate::kernel::Kernel;
use crate::portable::{BLOCK_LEN, Block};
use crate::secret::wipe;
use crate::tree::{Node, is_secret};

/// Reads the output of a message at any position.
///
/// [`Streaming::finalize_xof`](crate::Streaming::finalize_xof) makes one. It
/// holds the inputs of the last compression and no message, so it reads and
/// seeks without hashing the message again. A clone reads on from the same
/// position on its own. No method allocates.
///
/// The output has 2^64 - 1 bytes. With the `std` feature the reader implements
/// [`std::io::Read`] and reports the end of the output as the end of a file.
///
/// The inputs it holds are overwritten on drop if the message was hashed under a
/// key or was key material.
///
/// ```
/// use thin_rust_blake3::Hasher;
///
/// let mut hasher = Hasher::new();
/// hasher.update(b"abc");
/// let mut reader = hasher.finalize_xof();
/// let mut whole = [0; 100];
/// reader.fill(&mut whole);
///
/// let mut part = [0; 10];
/// reader.set_position(90);
/// reader.fill(&mut part);
/// assert_eq!(part, whole[90..]);
/// assert_eq!(reader.position(), 100);
/// ```
#[derive(Clone)]
pub struct OutputReader {
    root: Node,
    kernel: &'static Kernel,
    position: u64,
}

impl OutputReader {
    pub(crate) const fn new(root: Node, kernel: &'static Kernel) -> Self {
        Self {
            root,
            kernel,
            position: 0,
        }
    }

    /// The position of the next byte.
    #[must_use]
    pub const fn position(&self) -> u64 {
        self.position
    }

    /// Moves to an absolute position. The greatest one is the end of the
    /// output.
    pub const fn set_position(&mut self, position: u64) {
        self.position = position;
    }

    /// Keeps the current position and adds room for one block of output.
    /// Use this for short reads or repeated seeks within a block.
    #[must_use]
    pub fn buffered(self) -> BufferedOutputReader {
        BufferedOutputReader {
            reader: self,
            cache: Cache {
                number: Cache::EMPTY,
                bytes: [0; BLOCK_LEN],
            },
        }
    }

    /// Fills `out` with the next bytes and moves past them.
    ///
    /// # Panics
    ///
    /// When fewer than `out.len()` bytes are left before the end of the output.
    /// Neither the position nor `out` has changed then.
    pub fn fill(&mut self, out: &mut [u8]) {
        self.fill_with(out, None);
    }

    #[inline]
    fn fill_with(&mut self, out: &mut [u8], mut cache: Option<&mut Cache>) {
        if out.is_empty() {
            return;
        }
        let (end, too_long) = self.position.overflowing_add(out.len() as u64);
        assert!(!too_long, "the output of BLAKE3 ends after 2^64 - 1 bytes");
        let mut number = self.position / BLOCK_LEN as u64;
        #[expect(clippy::cast_possible_truncation, reason = "below 64")]
        let skipped = (self.position % BLOCK_LEN as u64) as usize;
        self.position = end;
        let mut rest = out;
        if skipped > 0 || cache.as_ref().is_some_and(|block| block.number == number) {
            let (head, tail) = rest.split_at_mut(rest.len().min(BLOCK_LEN - skipped));
            if let Some(block) = cache.as_deref_mut() {
                block.copy(self, number, skipped, head);
            } else {
                let mut block: Block = [0; BLOCK_LEN];
                self.start_of(number, &mut block);
                head.copy_from_slice(&block[skipped..skipped + head.len()]);
            }
            if tail.is_empty() {
                return;
            }
            number = number.wrapping_add(1);
            rest = tail;
        }
        let (mut blocks, tail) = rest.as_chunks_mut::<BLOCK_LEN>();
        if let Some(lanes) = &self.kernel.lanes {
            while blocks.len() >= lanes.cost.output {
                let (now, later) = blocks.split_at_mut(blocks.len().min(lanes.width));
                (lanes.expand)(&self.root, number, now);
                number = number.wrapping_add(now.len() as u64);
                blocks = later;
            }
        }
        for block in blocks {
            self.start_of(number, block);
            number = number.wrapping_add(1);
        }
        if !tail.is_empty() {
            if let Some(block) = cache {
                block.copy(self, number, 0, tail);
            } else {
                self.start_of(number, tail);
            }
        }
    }

    #[cfg(feature = "std")]
    fn read_up_to(&mut self, out: &mut [u8], cache: Option<&mut Cache>) -> usize {
        let left = usize::try_from(u64::MAX - self.position).unwrap_or(usize::MAX);
        let count = out.len().min(left);
        self.fill_with(&mut out[..count], cache);
        count
    }

    /// The first bytes of a block of output, at most the whole of it.
    #[inline]
    fn start_of(&self, number: u64, out: &mut [u8]) {
        let words = self.root.output(self.kernel, number);
        let (whole, rest) = out.as_chunks_mut::<4>();
        if let Some(word) = words.get(whole.len()) {
            for (byte, value) in rest.iter_mut().zip(word.to_le_bytes()) {
                *byte = value;
            }
        }
        for (bytes, word) in whole.iter_mut().zip(words) {
            *bytes = word.to_le_bytes();
        }
    }
}

impl Drop for OutputReader {
    fn drop(&mut self) {
        if is_secret(self.root.flags) {
            wipe(core::slice::from_mut(&mut self.root));
        }
    }
}

/// Shows the position alone, so that no secret reaches a log.
impl fmt::Debug for OutputReader {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OutputReader")
            .field("position", &self.position)
            .finish_non_exhaustive()
    }
}

#[cfg(feature = "std")]
impl std::io::Read for OutputReader {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        Ok(self.read_up_to(out, None))
    }
}

/// An [`OutputReader`] that saves one 64-byte block inline for short reads.
///
/// [`OutputReader::buffered`] makes one. A seek within the saved block
/// reuses it. Whole runs can still fill the destination directly. A clone
/// owns its copy and advances independently. No method allocates.
///
/// In keyed and key derivation modes the saved bytes are overwritten on
/// replacement and drop. With `std`, [`std::io::Read`] stops at the end of
/// the same 2^64 - 1 bytes as the direct reader.
#[derive(Clone)]
pub struct BufferedOutputReader {
    reader: OutputReader,
    cache: Cache,
}

impl BufferedOutputReader {
    /// The position of the next byte.
    #[must_use]
    pub const fn position(&self) -> u64 {
        self.reader.position()
    }

    /// Moves to an absolute position. The greatest one is the end of output.
    pub const fn set_position(&mut self, position: u64) {
        self.reader.set_position(position);
    }

    /// Fills `out` with the next bytes and moves past them.
    ///
    /// # Panics
    ///
    /// When fewer than `out.len()` bytes remain. The position, saved block
    /// and destination are unchanged on failure.
    pub fn fill(&mut self, out: &mut [u8]) {
        self.reader.fill_with(out, Some(&mut self.cache));
    }
}

#[derive(Clone)]
struct Cache {
    number: u64,
    bytes: Block,
}

impl Cache {
    // Even the last block number has only 58 bits.
    const EMPTY: u64 = u64::MAX;

    fn clear_secret(&mut self, reader: &OutputReader) {
        if self.number != Self::EMPTY && is_secret(reader.root.flags) {
            wipe(&mut self.bytes);
        }
    }

    #[inline]
    fn copy(&mut self, reader: &OutputReader, number: u64, skip: usize, out: &mut [u8]) {
        if self.number != number {
            self.clear_secret(reader);
            // Position u64::MAX denotes the end, so the last block is short.
            let len = BLOCK_LEN - usize::from(number == u64::MAX / BLOCK_LEN as u64);
            reader.start_of(number, &mut self.bytes[..len]);
            self.number = number;
        }
        out.copy_from_slice(&self.bytes[skip..skip + out.len()]);
    }
}

impl Drop for BufferedOutputReader {
    fn drop(&mut self) {
        self.cache.clear_secret(&self.reader);
    }
}

impl fmt::Debug for BufferedOutputReader {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BufferedOutputReader")
            .field("position", &self.position())
            .finish_non_exhaustive()
    }
}

#[cfg(feature = "std")]
impl std::io::Read for BufferedOutputReader {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        Ok(self.reader.read_up_to(out, Some(&mut self.cache)))
    }
}
