// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Storage that is overwritten when it is dropped.

use core::hint::black_box;
use core::sync::atomic::{Ordering, compiler_fence};

use thin_rust_sha2::{Digest as _, Sha256};

/// A value whose secret content can be replaced in place by a public one.
pub(crate) trait Overwrite {
    fn overwrite(&mut self);
}

impl<const N: usize> Overwrite for [u8; N] {
    fn overwrite(&mut self) {
        *self = [0; N];
    }
}

/// The state words take the initial value of SHA-256, and the partial block and
/// the count of bytes become zero.
impl Overwrite for Sha256 {
    fn overwrite(&mut self) {
        self.reset();
    }
}

/// A value that is overwritten on drop. The store is kept by handing the value to
/// [`black_box`], which is best effort, in front of a compiler fence. A clone is a
/// second value under the same rule.
#[derive(Clone)]
pub(crate) struct Secret<T: Overwrite>(pub(crate) T);

impl<T: Overwrite> Secret<T> {
    fn wipe(&mut self) {
        self.0.overwrite();
        black_box(&mut self.0);
        compiler_fence(Ordering::SeqCst);
    }
}

impl<T: Overwrite> Drop for Secret<T> {
    fn drop(&mut self) {
        self.wipe();
    }
}

/// Runs `work` and then overwrites the stack that it used.
///
/// `work` runs in a function that is never inlined, and [`cover`] is called from the same
/// place, so both begin at the same depth and the frame of `work` is covered with all
/// that it calls. The frame of the caller is not. `work` therefore keeps every secret in
/// variables of its own or behind a reference.
#[inline]
pub(crate) fn covered(work: impl FnOnce()) {
    #[inline(never)]
    fn run(work: impl FnOnce()) {
        work();
    }
    run(work);
    cover();
}

/// Calls [`cover`] when it is dropped, for a function that returns a keyed state by
/// value. The drop follows the write of the returned value, and no statement does.
pub(crate) struct CoverOnDrop;

impl Drop for CoverOnDrop {
    fn drop(&mut self) {
        cover();
    }
}

/// Overwrites the next [`COVERED`] bytes of the stack. [`black_box`] keeps the store,
/// which is best effort.
#[inline(never)]
#[cfg_attr(
    debug_assertions,
    expect(
        clippy::large_stack_arrays,
        reason = "its place on the stack is its use"
    )
)]
fn cover() {
    black_box(&mut [0_u8; COVERED]);
}

/// The size of the cover in bytes, chosen from the stack that the calls use on x86-64. An
/// optimized build uses less than 2 KiB at every optimization level, most of it in
/// `pbkdf2`. A build without optimization uses up to 23 KiB, with the SHA extensions,
/// where each vector operation is a call. One size for both would make a short code
/// several times as expensive.
const COVERED: usize = if cfg!(debug_assertions) {
    32 << 10
} else {
    3 << 10
};

#[cfg(test)]
mod tests {
    use core::cell::Cell;

    use super::{Overwrite, Secret};
    use thin_rust_sha2::Sha256;

    /// Nothing of the key is left in a hash state or an array: the state goes on
    /// as a new one, whether it held whole blocks or a partial one.
    #[test]
    fn wiping_leaves_nothing_of_the_content() {
        for len in [32, 64, 100] {
            let mut state = Secret(Sha256::new());
            state.0.update(&[0xa5; 100][..len]);
            state.wipe();
            state.0.update(b"abc");
            assert_eq!(state.0.finalize_reset_array(), Sha256::digest(b"abc"));
        }
        let mut block = Secret([0xa5; 64]);
        block.wipe();
        assert_eq!(block.0, [0; 64]);
    }

    /// Dropping a value and dropping its clone overwrite each of the two.
    #[test]
    fn every_value_is_overwritten_when_it_is_dropped() {
        #[derive(Clone)]
        struct Observed<'a>(&'a Cell<u32>);
        impl Overwrite for Observed<'_> {
            fn overwrite(&mut self) {
                self.0.set(self.0.get() + 1);
            }
        }
        let count = Cell::new(0);
        let first = Secret(Observed(&count));
        drop(first.clone());
        assert_eq!(count.get(), 1);
        drop(first);
        assert_eq!(count.get(), 2);
    }
}
