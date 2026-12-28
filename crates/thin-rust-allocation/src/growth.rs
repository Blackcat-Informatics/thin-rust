// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Growth policies and exact counts, none of which allocates.

use alloc::string::String;
use core::alloc::Layout;

use crate::StorageError;

/// The least extent, in bytes, that is resized in place. A copy of fewer bytes
/// takes less time than the call that resizes the allocation.
pub(crate) const IN_PLACE: usize = 1024;

/// Increase an exact operation count, preserving its value on overflow.
///
/// # Errors
/// Returns [`StorageError::SizeOverflow`] when another count is unrepresentable.
#[inline]
pub fn increment_count(value: &mut u64) -> Result<(), StorageError> {
    *value = value.checked_add(1).ok_or(StorageError::SizeOverflow)?;
    Ok(())
}

/// Copy text after the caller's original reservation policy admits its destination.
///
/// # Errors
/// Propagates the reservation policy's original failure before copying any bytes.
pub fn string_with_reserve<E>(
    input: &str,
    reserve: impl FnOnce(&mut String, usize) -> Result<(), E>,
) -> Result<String, E> {
    let mut text = String::new();
    reserve(&mut text, input.len())?;
    text.push_str(input);
    Ok(text)
}

/// Amortized array capacity shared by native vectors and UTF-8 buffers.
/// Empty buffers start with eight byte elements, four elements up to 1 KiB
/// each, or one larger element. Nonempty buffers double their existing capacity,
/// or use the required extent when it is larger. The returned concrete layout
/// must be admitted before allocating; this function itself allocates nothing.
///
/// # Errors
/// Returns capacity overflow before any destination allocation.
pub fn growth_capacity<T>(capacity: usize, required: usize) -> Result<usize, StorageError> {
    if required <= capacity {
        return Ok(capacity);
    }
    let first = if capacity != 0 {
        0
    } else if size_of::<T>() == 1 {
        8
    } else if size_of::<T>() <= 1024 {
        4
    } else {
        1
    };
    capacity
        .checked_mul(2)
        .map(|doubled| doubled.max(required).max(first))
        .ok_or(StorageError::SizeOverflow)
}

/// Amortized array capacity for vectors that grow with a whole data set.
/// A nonempty buffer grows by a quarter of its capacity, by the required extent
/// when that is larger, and an empty one starts as [`growth_capacity`] does. No
/// growth is smaller than that first capacity. Where a quarter of the capacity is
/// at least as large, at most a fifth of the new buffer is slack, and while a
/// replacement is copied the old and new buffers together hold at most 2.25 times
/// the stored length, where doubling would hold up to three times. A smaller buffer
/// can pass both bounds: four elements grow to eight. The returned concrete layout
/// must be admitted before allocating; this function itself allocates nothing.
///
/// # Errors
/// Returns capacity overflow before any destination allocation.
pub fn bounded_growth_capacity<T>(capacity: usize, required: usize) -> Result<usize, StorageError> {
    if required <= capacity {
        return Ok(capacity);
    }
    let first = growth_capacity::<T>(0, 1)?;
    capacity
        .checked_add((capacity / 4).max(first))
        .map(|grown| grown.max(required))
        .ok_or(StorageError::SizeOverflow)
}

/// Exact replacement and previous array layouts for a native heap insertion.
/// The existing backing array remains live while the replacement is born.
///
/// # Errors
/// Returns count, capacity or layout overflow before allocation.
pub fn heap_insertion_layout<T: Ord>(
    heap: &alloc::collections::BinaryHeap<T>,
) -> Result<Option<(usize, usize)>, StorageError> {
    let required = heap
        .len()
        .checked_add(1)
        .ok_or(StorageError::SizeOverflow)?;
    if required <= heap.capacity() {
        return Ok(None);
    }
    let capacity = growth_capacity::<T>(heap.capacity(), required)?;
    let replacement = Layout::array::<T>(capacity)
        .map_err(|_| StorageError::SizeOverflow)?
        .size();
    let previous = Layout::array::<T>(heap.capacity())
        .map_err(|_| StorageError::SizeOverflow)?
        .size();
    Ok(Some((replacement, previous)))
}
