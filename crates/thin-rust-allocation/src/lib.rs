// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Charge each allocation to an account before it is made, and refuse it with a typed
//! error at a limit that the caller sets.
//!
//! [`Memory`] keeps the live bytes of one computation against an [`Admission`], the
//! account. Vectors, strings, boxes, heaps and the [`OrderedTable`] grow through it.
//! [`Shared`], [`SharedOwned`], [`SharedText`] and [`SharedBuffer`] share storage whose
//! layout the caller admits.
//!
//! ```
//! use thin_rust_allocation::{Ceiling, Memory, StorageError};
//!
//! let mut account = Ceiling(16);
//! let mut memory = Memory::new(&mut account);
//! let mut values = Vec::new();
//! memory.reserve(&mut values, 2)?;
//! values.extend([1_u64, 2]);
//! assert_eq!(memory.push(&mut values, 3), Err(StorageError::AdmissionFailed));
//! assert_eq!(values, [1, 2]);
//! memory.release_vec(values)?;
//! # Ok::<(), StorageError>(())
//! ```
//!
//! # What is charged
//!
//! The account receives each total before the allocation and after the release. It sees
//! the requested layouts. [`Shared::allocation_layout`] states the
//! layout of a shared value beside one count, and [`SharedBuffer::required_bytes`] that
//! of all destinations of an array. The kernel requests exactly these layouts. The base
//! path requests some words more for each owner and charges the same, so that a limit
//! refuses the same inputs on every path.
//!
//! # Two paths
//!
//! The base path is safe code. It is built on every target, and WebAssembly holds it
//! alone. On every other target one kernel module replaces the forms that safe code
//! cannot express in one allocation: [`try_boxed`], [`Shared`], [`SharedView`],
//! [`SharedOwned`], the array of a [`SharedBuffer`] and the shrink of a boxed slice from
//! 1,024 bytes. The items, their results and their refusals are the same on both paths.
//! The compiler flag `--cfg thin_rust_allocation_base` selects the base path alone.
//!
//! # Where the process can stop
//!
//! Every reservation of a buffer, a boxed slice, a [`try_boxed_one`] box and the storage
//! of a shared value returns a typed refusal on both paths. With the kernel every box,
//! every shared owner and every view does so as well, or allocates nothing. On the base
//! path three small allocations have no refusal in safe code, and the process stops if
//! memory is exhausted at one of them:
//!
//! * the control block of a [`Shared`], [`SharedOwned`], [`SharedText`] or
//!   [`SharedBuffer`], of three to five machine words;
//! * the closure that a [`SharedView`] stores;
//! * the box of [`try_boxed`], [`Memory::boxed`] and [`Memory::boxed_retaining`], if it
//!   fails directly after a reservation of the same layout was served and freed.
//!
//! On both paths the rendering of `StandardCause::presentation` and the conversion of a
//! `String` or a borrowed text into an [`OwnedText`] allocate as the standard library
//! does. Both conversions copy the text.
//!
//! # The limit of owners
//!
//! A clone is refused at half of the greatest count. With the kernel the refusal is
//! exact: the check and the count are one atomic step. On the base path they are two,
//! so threads that race for the last place can pass it. The count then exceeds the limit
//! by one, and the next of these threads stops the process, as a clone of the standard
//! shared pointer does there.
//!
//! # Features
//!
//! The crate needs `alloc`. The default feature `std` adds `StandardCause` and
//! `retain_standard_cause`, whose text is rendered once behind a lock, and enables `std`
//! of `thin-rust-error`. It changes no other item.

#![deny(unsafe_code)]
#![no_std]
#![expect(
    clippy::map_err_ignore,
    reason = "a layout or reservation error holds nothing that the typed refusal lacks"
)]

extern crate alloc;
#[cfg(any(test, feature = "std"))]
extern crate std;

/// Compiles the examples of the README as documentation tests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeExamples;

mod account;
#[cfg_attr(
    all(not(target_family = "wasm"), not(thin_rust_allocation_base), not(test)),
    expect(dead_code, reason = "the kernel replaces these forms in this build")
)]
mod base;
mod boxed;
mod cause;
mod error;
/// The form of each operation that this build uses.
mod form {
    #[cfg(not(all(not(target_family = "wasm"), not(thin_rust_allocation_base))))]
    pub(crate) use crate::base::{
        Block, OwnedBlock, Range, View, try_boxed_retaining, try_shrink_to_fit,
    };
    #[cfg(all(not(target_family = "wasm"), not(thin_rust_allocation_base)))]
    pub(crate) use crate::kernel::{
        Block, OwnedBlock, Range, View, try_boxed_retaining, try_shrink_to_fit,
    };
}
#[cfg(test)]
mod forms;
mod growth;
#[cfg(all(not(target_family = "wasm"), not(thin_rust_allocation_base)))]
#[cfg_attr(
    all(not(target_family = "wasm"), not(thin_rust_allocation_base)),
    expect(
        unsafe_code,
        reason = "the optimal form beside a safe base path: each block carries its proof"
    )
)]
mod kernel;
mod memory;
mod ordered;
mod shared;
mod text;
mod text_out;

pub use account::{Admission, Ceiling, OwnedAdmission, Resident};
pub use boxed::{try_boxed, try_boxed_one};
pub use cause::{NativeCause, retain_native_cause};
#[cfg(feature = "std")]
pub use cause::{StandardCause, retain_standard_cause};
pub use error::{CapacityError, StorageError};
pub use growth::{
    bounded_growth_capacity, growth_capacity, heap_insertion_layout, increment_count,
    string_with_reserve,
};
pub use memory::Memory;
pub use ordered::{
    OrderedEntry, OrderedIter, OrderedRange, OrderedSlot, OrderedTable, SortedError,
};
pub use shared::{
    Shared, SharedAllocError, SharedBuffer, SharedBufferMut, SharedCloneError, SharedOwned,
    SharedText, SharedView,
};
pub use text::OwnedText;
pub use text_out::TextOut;
