// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The overwrite of the stack after an operation on a secret.
//!
//! A function cannot overwrite the frame of its caller. A public operation on a
//! secret therefore does nothing but call [`covered`] with an inner function that
//! is never inlined and does all the work. Each call from there down to the
//! inner function is the last expression of its caller, so that the result goes
//! straight to its place in the frame that receives it, with no copy between.

use core::hint::black_box;

/// The words that are overwritten.
///
/// On x86-64, on 32-bit x86 and in WebAssembly the frames of an operation go down
/// less than 4 KiB in an optimized build and less than 43 KiB in one without
/// optimization. No other target was measured. The rest is room for a compiler
/// that needs more. Without optimization each step of the curve arithmetic has
/// storage of its own. The source of a crate cannot see the level of
/// optimization without a build script. Debug assertions, which go with it in
/// the profiles of Cargo, stand for it.
const WORDS: usize = if cfg!(debug_assertions) { 6144 } else { 768 };

/// Runs `work` and then overwrites the stack that it used.
#[inline]
pub(crate) fn covered<T>(work: impl FnOnce() -> T) -> T {
    let _cover = Cover;
    lowered(work)
}

/// Overwrites the unused stack on drop.
struct Cover;

impl Drop for Cover {
    #[inline]
    fn drop(&mut self) {
        overwrite();
    }
}

/// Fills a frame of its own with zeros. `black_box` keeps the stores.
#[inline(never)]
#[cfg_attr(
    debug_assertions,
    expect(
        clippy::large_stack_arrays,
        reason = "the frame covers one that an operation has just used"
    )
)]
fn overwrite() {
    let mut frame = [0_u64; WORDS];
    black_box(&mut frame);
}

/// Runs `work` below a gap. The first bytes of the frame of [`overwrite`] can be
/// padding or a saved register, which no store of zeros reaches. The gap keeps
/// the frame of `work` clear of them.
#[inline(never)]
fn lowered<T>(work: impl FnOnce() -> T) -> T {
    let _gap = Gap([0; 8]);
    work()
}

/// Storage that stays in its frame until it drops.
struct Gap([u64; 8]);

impl Drop for Gap {
    #[inline]
    fn drop(&mut self) {
        black_box(&mut self.0);
    }
}
