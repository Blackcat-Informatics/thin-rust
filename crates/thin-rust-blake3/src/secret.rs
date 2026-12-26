// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The overwrite of storage that held a key or message bytes.

use core::hint::black_box;
use core::sync::atomic::{Ordering, compiler_fence};

/// Overwrites every slot with its default, which is zero for the integers.
///
/// The stores are passed to `black_box` and fenced, which gives the compiler no
/// ground to drop them. Rust does not promise that it keeps them: `black_box`
/// is best effort. Copies that the compiler makes in registers or on the stack
/// are out of reach.
#[inline]
pub(crate) fn wipe<T: Copy + Default>(slots: &mut [T]) {
    slots.fill(T::default());
    black_box(&mut *slots);
    compiler_fence(Ordering::SeqCst);
}
