// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Best-effort overwriting of the stack that secret work used.

/// Overwrites the next `N` bytes of the stack below the caller with zeros.
///
/// The store is best effort: the compiler controls the layout of the stack and
/// may keep copies in registers. Call it from a function that is never inlined,
/// at the depth where the work whose stack is covered also began. The caller
/// chooses `N` for the stack its work uses, and leaves that much stack free.
#[inline(never)]
pub fn cover_stack<const N: usize>() {
    core::hint::black_box(&mut [0_u8; N]);
}

/// Runs `work` and then overwrites the next `N` bytes of the stack below the caller.
///
/// `work` runs in a function that is never inlined, and [`cover_stack`] is called
/// from the same place, so both begin at the same depth and the frame of `work` is
/// covered with all that it calls. The frame of the caller is not. `work` therefore
/// keeps every secret in variables of its own or behind a reference.
///
/// ```
/// let mut sum = 0_u32;
/// thin_rust_stack::covered::<4096>(|| {
///     let secret = [3_u32; 4];
///     sum = secret.iter().sum();
/// });
/// assert_eq!(sum, 12);
/// ```
#[inline]
pub fn covered<const N: usize>(work: impl FnOnce()) {
    #[inline(never)]
    fn run(work: impl FnOnce()) {
        work();
    }
    run(work);
    cover_stack::<N>();
}
