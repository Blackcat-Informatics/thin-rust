// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Fallible boxes of one value.

use alloc::boxed::Box;
use alloc::collections::TryReserveError;

use crate::base::try_boxed_one_retaining;
use crate::form::try_boxed_retaining;

/// Allocate one concrete owner fallibly, retaining the single-element array
/// type so conversion never requires a second allocation.
///
/// # Errors
/// Returns the allocator's original reservation failure.
pub fn try_boxed_one<T>(value: T) -> Result<Box<[T; 1]>, TryReserveError> {
    try_boxed_one_retaining(value).map_err(|(_, cause)| cause)
}

/// Fallibly allocate one sized payload.
///
/// The native kernel allocates once and reports every refusal. The base path
/// reserves the storage first, which reports a refusal, and then gives it back to
/// the allocator for the box itself. There the process stops where the allocator
/// serves the reservation and refuses the box of the same layout directly after it,
/// as when another thread takes the last memory in between. [`try_boxed_one`] has no
/// such case and takes one allocation on both paths.
///
/// # Errors
/// Returns the allocator refusal before ownership is published.
pub fn try_boxed<T>(value: T) -> Result<Box<T>, TryReserveError> {
    try_boxed_retaining(value).map_err(|(_, cause)| cause)
}
