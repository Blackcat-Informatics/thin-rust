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
//! the requested layouts. The layout of a shared value, as
//! [`Shared::allocation_layout`] and [`SharedBuffer::required_bytes`] state it, holds the
//! value and one count. The standard shared pointer behind it takes a few machine words
//! more, which no account sees. A limit therefore refuses the same inputs whatever form
//! holds the value.
//!
//! # Where the process can stop
//!
//! Every reservation of a buffer, a boxed slice, a [`try_boxed_one`] box and the storage
//! of a shared value returns a typed refusal. Three small allocations have none in the
//! standard library, and the process stops if memory is exhausted at one of them:
//!
//! * the control block of a [`Shared`], [`SharedOwned`], [`SharedText`] or
//!   [`SharedBuffer`], of three to five machine words;
//! * the closure that a [`SharedView`] stores;
//! * the box of [`try_boxed`], [`Memory::boxed`] and [`Memory::boxed_retaining`], if it
//!   fails directly after a reservation of the same layout was served and freed.
//!
//! The rendering of `StandardCause::presentation` and the conversion of a borrowed text
//! into an [`OwnedText`] allocate as the standard library does.
//!
//! # Features
//!
//! The crate needs `alloc`. The default feature `std` adds `StandardCause` and
//! `retain_standard_cause`, whose text is rendered once behind a lock, and enables `std`
//! of `thin-rust-error`. It changes no other item.

#![forbid(unsafe_code)]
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
mod base;
mod boxed;
mod cause;
mod error;
mod growth;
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
pub use ordered::{OrderedEntry, OrderedIter, OrderedRange, OrderedSlot, OrderedTable};
pub use shared::{
    Shared, SharedAllocError, SharedBuffer, SharedBufferMut, SharedCloneError, SharedOwned,
    SharedText, SharedView,
};
pub use text::OwnedText;
pub use text_out::TextOut;
