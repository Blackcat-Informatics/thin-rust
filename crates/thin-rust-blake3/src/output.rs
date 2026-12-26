// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Output of any length.

use core::fmt;

use crate::kernel::Kernel;
use crate::portable::{BLOCK_LEN, Block};
use crate::secret::wipe;
use crate::tree::Node;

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
/// The inputs it holds are overwritten on drop.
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

    /// Fills `out` with the next bytes and moves past them.
    ///
    /// # Panics
    ///
    /// When fewer than `out.len()` bytes are left before the end of the output.
    /// Neither the position nor `out` has changed then.
    pub fn fill(&mut self, out: &mut [u8]) {
        let (end, too_long) = self.position.overflowing_add(out.len() as u64);
        assert!(!too_long, "the output of BLAKE3 ends after 2^64 - 1 bytes");
        let mut number = self.position / BLOCK_LEN as u64;
        #[expect(clippy::cast_possible_truncation, reason = "below 64")]
        let skipped = (self.position % BLOCK_LEN as u64) as usize;
        self.position = end;
        let mut rest = out;
        if skipped > 0 {
            let (head, tail) = rest.split_at_mut(rest.len().min(BLOCK_LEN - skipped));
            head.copy_from_slice(&self.block(number)[skipped..skipped + head.len()]);
            number = number.wrapping_add(1);
            rest = tail;
        }
        let (mut blocks, tail) = rest.as_chunks_mut::<BLOCK_LEN>();
        if let Some(lanes) = &self.kernel.lanes {
            while blocks.len() >= 2 {
                let (now, later) = blocks.split_at_mut(blocks.len().min(lanes.width));
                (lanes.expand)(&self.root, number, now);
                number = number.wrapping_add(now.len() as u64);
                blocks = later;
            }
        }
        for block in blocks {
            *block = self.block(number);
            number = number.wrapping_add(1);
        }
        if !tail.is_empty() {
            tail.copy_from_slice(&self.block(number)[..tail.len()]);
        }
    }

    fn block(&self, number: u64) -> Block {
        let mut block = [0; BLOCK_LEN];
        let words = self.root.output(self.kernel, number);
        for (bytes, word) in block.as_chunks_mut::<4>().0.iter_mut().zip(words) {
            *bytes = word.to_le_bytes();
        }
        block
    }
}

impl Drop for OutputReader {
    fn drop(&mut self) {
        wipe(core::slice::from_mut(&mut self.root));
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
        let left = usize::try_from(u64::MAX - self.position).unwrap_or(usize::MAX);
        let count = out.len().min(left);
        self.fill(&mut out[..count]);
        Ok(count)
    }
}
