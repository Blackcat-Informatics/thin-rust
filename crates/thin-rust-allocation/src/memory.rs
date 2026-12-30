// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Exact accounting of live buffers against one account.

#![expect(
    clippy::string_slice,
    reason = "each cut is moved back to a character boundary first"
)]

use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;
use core::alloc::Layout;
use core::fmt;

use crate::form;
use crate::growth::{IN_PLACE, growth_capacity, heap_insertion_layout, string_with_reserve};
use crate::{Admission, StorageError};

/// Exact accounting of the live buffers of one computation.
/// The borrowed callback itself is stack storage, never a retained payload owner.
/// After a native result leaves, its caller retains the original admission grant
/// with that result; use `admitted_bytes` only after construction scratch has died.
pub struct Memory<'a, S: Admission + ?Sized> {
    storage: &'a mut S,
    live: usize,
}

impl<'a, S: Admission + ?Sized> Memory<'a, S> {
    /// Lend the original account to a native carrier that owns a resumed Memory
    /// view. The returned total is that view's exact admitted layout counter,
    /// never a measurement of an already constructed payload. The carrier
    /// completes or destroys its scratch before returning the same counter.
    pub fn with_account<T>(&mut self, body: impl FnOnce(&mut S, usize) -> (T, usize)) -> T {
        let (value, admitted) = body(self.storage, self.live);
        self.live = admitted;
        value
    }
    /// Start one native computation with no owned heap capacity.
    /// All nonempty buffers passed to this memory must have been allocated through
    /// it, or explicitly included with `add_bytes` under the same original grant.
    #[must_use]
    pub fn new(storage: &'a mut S) -> Self {
        Self { storage, live: 0 }
    }

    /// Resume a native computation under the same original admission grant.
    /// `live_bytes` must be the requested layout total already owned by `storage`;
    /// the caller keeps those payloads alive until this memory adopts or releases
    /// them. This constructor allocates nothing and does not resize the grant.
    #[must_use]
    pub fn resume(storage: &'a mut S, live_bytes: usize) -> Self {
        Self {
            storage,
            live: live_bytes,
        }
    }

    /// The currently admitted requested layouts of payload and working buffers.
    /// Read the surviving total only after construction scratch has been released.
    #[must_use]
    pub const fn admitted_bytes(&self) -> usize {
        self.live
    }

    /// Run a native child body under this same original admission. On physical
    /// failure, the body's owned locals die before their original grant delta is
    /// released. Successful returned payloads keep their original grant unchanged.
    /// This never observes or adopts a resident factory's returned payload.
    ///
    /// The body may grow or release only the buffers that it made. The refund after a
    /// failure takes back every charge of the body, so a buffer of the caller that the
    /// body grew would stay in use without its charge.
    ///
    /// # Errors
    /// Returns the body's first physical failure. Refund failure after that
    /// failure cannot replace it; successful child payload keeps its original grant.
    pub fn scope<T>(
        &mut self,
        body: impl FnOnce(&mut Self) -> Result<T, StorageError>,
    ) -> Result<T, StorageError> {
        self.try_scope(body)
    }

    /// Consume originally admitted inputs while constructing their replacement.
    /// The owning closure must destroy all consumed inputs and partial output on
    /// failure. It must leave unrelated preexisting owners alive and admitted.
    /// Successful output retains its original grant; failure refunds the consumed
    /// input and all new scratch after destruction, preserving unrelated grants.
    ///
    /// # Errors
    /// Returns an unbalanced input layout or the body's first storage refusal.
    /// A refused cleanup shrink never replaces the original failure.
    pub fn consuming_scope<T>(
        &mut self,
        input_bytes: usize,
        body: impl FnOnce(&mut Self) -> Result<T, StorageError>,
    ) -> Result<T, StorageError> {
        let unrelated = self
            .live
            .checked_sub(input_bytes)
            .ok_or(StorageError::SizeOverflow)?;
        let result = body(self);
        if result.is_err()
            && let Some(released) = self.live.checked_sub(unrelated)
        {
            let _ = self.release_bytes(released);
        }
        result
    }

    /// Scope native construction while preserving its original typed domain error.
    /// Failed local payloads die before their original grant delta is released.
    ///
    /// The body may grow or release only the buffers that it made. The refund after a
    /// failure takes back every charge of the body, so a buffer of the caller that the
    /// body grew would stay in use without its charge.
    ///
    /// # Errors
    /// Returns the first domain failure; a refund refusal never replaces it.
    /// Any returned error payload retains its own original owner independently
    /// of the released child buffers, just as a successful retained payload does.
    pub fn try_scope<T, E>(
        &mut self,
        body: impl FnOnce(&mut Self) -> Result<T, E>,
    ) -> Result<T, E> {
        let baseline = self.live;
        match body(self) {
            Ok(value) => Ok(value),
            Err(original) => {
                // The body's locals have died. Attempt their original refund even
                // when a sticky caller now refuses shrink; the original operation
                // error remains authoritative. A failed refund keeps the existing
                // grant intact until its owner dies, never freeing it too early.
                if let Some(released) = self.live.checked_sub(baseline) {
                    let _ = self.release_bytes(released);
                }
                Err(original)
            }
        }
    }

    /// Borrow the original admission mutably, for a factory that charges it itself.
    pub fn admission_mut(&mut self) -> &mut S {
        self.storage
    }
    /// Inspect the original account's native capabilities without mutation.
    #[must_use]
    pub fn admission(&self) -> &S {
        self.storage
    }

    /// Admit a native payload's concrete layout before calling its fallible factory.
    ///
    /// # Errors
    /// Returns checked live-byte overflow or the caller's original refusal marker.
    pub fn add_bytes(&mut self, bytes: usize) -> Result<(), StorageError> {
        self.add(bytes)
    }

    /// Move an originally admitted array into another admitted array.
    /// Empty destinations reuse the original buffer; otherwise both buffers stay
    /// covered through growth and the source capacity is released after destruction.
    /// A refusal destroys and refunds the source as well. The destination then keeps
    /// the elements that moved before it, in order.
    ///
    /// # Errors
    /// Returns the first checked layout, allocator or original admission refusal.
    pub fn append<T>(
        &mut self,
        destination: &mut Vec<T>,
        source: Vec<T>,
    ) -> Result<(), StorageError> {
        if destination.is_empty() {
            let previous = core::mem::replace(destination, source);
            return self.release_vec(previous);
        }
        let bytes = Layout::array::<T>(source.capacity())
            .map_err(|_| StorageError::SizeOverflow)?
            .size();
        let moved = self.extend(destination, source);
        let refund = self.release_bytes(bytes);
        moved.and(refund)
    }

    /// Release a concrete layout only after destroying its original allocation.
    ///
    /// # Errors
    /// Returns an unbalanced live-byte invariant or the caller's refusal marker.
    pub fn release_bytes(&mut self, bytes: usize) -> Result<(), StorageError> {
        self.remove(bytes)
    }

    fn add(&mut self, bytes: usize) -> Result<(), StorageError> {
        let next = self
            .live
            .checked_add(bytes)
            .ok_or(StorageError::SizeOverflow)?;
        if next != self.live {
            self.storage.resize(next)?;
        }
        self.live = next;
        Ok(())
    }

    fn remove(&mut self, bytes: usize) -> Result<(), StorageError> {
        let next = self
            .live
            .checked_sub(bytes)
            .ok_or(StorageError::SizeOverflow)?;
        if next != self.live {
            self.storage.resize(next)?;
        }
        self.live = next;
        Ok(())
    }

    /// Replace a vector buffer while both old and new layouts remain admitted.
    /// The old contents survive every refusal unchanged. The buffer must already
    /// belong to this memory's live total if it is nonempty. An account with progress
    /// enabled admits each piece of at most 256 bytes of the old contents before the
    /// allocator is asked and before any element moves.
    ///
    /// # Errors
    /// Returns checked layout overflow, or the first refusal of the admission, a
    /// progress step or the allocator.
    pub fn reserve<T>(&mut self, values: &mut Vec<T>, required: usize) -> Result<(), StorageError> {
        if required <= values.capacity() {
            return Ok(());
        }
        let old = Layout::array::<T>(values.capacity())
            .map_err(|_| StorageError::SizeOverflow)?
            .size();
        let next = Layout::array::<T>(required)
            .map_err(|_| StorageError::SizeOverflow)?
            .size();
        self.add(next)?;
        if self.storage.progress_enabled()
            && let Err(cause) = self.admit_move(size_of_val(values.as_slice()))
        {
            let _ = self.release_bytes(next);
            return Err(cause);
        }
        if self.storage.progress_enabled() && size_of_val(values.as_slice()) < IN_PLACE {
            let mut replacement = Vec::new();
            if replacement.try_reserve_exact(required).is_err() {
                let _ = self.release_bytes(next);
                return Err(StorageError::AllocationFailed);
            }
            // Global Vec's exact reservation requests precisely the certified Layout.
            // Refuse a violated allocator/collection certificate before using it.
            if size_of::<T>() != 0 && replacement.capacity() != required {
                drop(replacement);
                let _ = self.release_bytes(next);
                return Err(StorageError::SizeOverflow);
            }
            replacement.append(values);
            drop(core::mem::replace(values, replacement));
            return self.remove(old);
        }
        // The allocator may grow this buffer in place. Admission still
        // covers both layouts, including an allocator that must move it.
        if values.try_reserve_exact(required - values.len()).is_err() {
            let _ = self.release_bytes(next);
            return Err(StorageError::AllocationFailed);
        }
        if size_of::<T>() != 0 && values.capacity() != required {
            // A broken capacity certificate is a hard invariant failure.
            // Destroy the mutated buffer before independently refunding
            // the two layouts we charged, preserving the original error.
            drop(core::mem::take(values));
            let _ = self.release_bytes(next);
            let _ = self.release_bytes(old);
            return Err(StorageError::SizeOverflow);
        }
        self.remove(old)
    }

    /// Ask for every piece of at most 256 bytes of a move before it starts, so that
    /// a refusal leaves the source complete.
    fn admit_move(&mut self, bytes: usize) -> Result<(), StorageError> {
        let mut offset = 0;
        while offset < bytes {
            let count = (bytes - offset).min(256);
            self.storage.checkpoint(count as u64)?;
            offset += count;
        }
        Ok(())
    }

    /// Admit a single boxed value before fallible physical construction.
    /// Its existing payload already belongs to this memory or an independent owner.
    ///
    /// # Errors
    /// Returns original admission, layout or allocator refusal.
    pub fn boxed<T>(&mut self, value: T) -> Result<Box<T>, StorageError> {
        self.boxed_retaining(value).map_err(|(_, cause)| cause)
    }

    /// Admit one exact box, returning its original payload on refusal.
    ///
    /// ```
    /// use thin_rust_allocation::{Memory, Resident};
    /// let mut resident = Resident;
    /// let mut memory = Memory::new(&mut resident);
    /// let value = memory.boxed_retaining(7_u32).unwrap();
    /// assert_eq!(*value, 7);
    /// drop(value);
    /// memory.release_bytes(size_of::<u32>()).unwrap();
    /// ```
    ///
    /// # Errors
    /// Returns the original payload with the admission or allocator cause.
    /// A refused refund keeps its conservative grant without replacing that cause.
    pub fn boxed_retaining<T>(&mut self, value: T) -> Result<Box<T>, (T, StorageError)> {
        let bytes = Layout::new::<T>().size();
        if let Err(cause) = self.add_bytes(bytes) {
            return Err((value, cause));
        }
        match form::try_boxed_retaining(value) {
            Ok(value) => Ok(value),
            Err((value, _)) => {
                let _ = self.release_bytes(bytes);
                Err((value, StorageError::AllocationFailed))
            }
        }
    }

    /// Freeze an originally admitted array without an infallible shrinking
    /// reallocation. If the array has spare capacity, its exact replacement is
    /// admitted while the original remains alive. An account with progress
    /// enabled admits each owning move before removing that element from the
    /// original array. Exact-capacity and zero-sized arrays need no relocation.
    ///
    /// # Errors
    /// Returns the first progress, layout, admission, allocator or refund refusal.
    /// On failure, both arrays are destroyed and their backing-layout refunds
    /// are attempted independently. A refused refund retains its conservative
    /// grant without replacing the original failure. Independently admitted
    /// element payloads keep their own release responsibilities.
    #[expect(
        clippy::expect_used,
        clippy::missing_panics_doc,
        reason = "the loop takes as many elements as the drain holds"
    )]
    pub fn boxed_slice<T>(&mut self, mut values: Vec<T>) -> Result<Box<[T]>, StorageError> {
        let progress = self.storage.progress_enabled();
        let prepared = (|| {
            if progress {
                self.storage.checkpoint(0)?;
            }
            if size_of::<T>() != 0 && values.capacity() != values.len() {
                if !progress {
                    let old = Layout::array::<T>(values.capacity())
                        .map_err(|_| StorageError::SizeOverflow)?
                        .size();
                    let next = Layout::array::<T>(values.len())
                        .map_err(|_| StorageError::SizeOverflow)?
                        .size();
                    self.add(next)?;
                    if let Err(cause) = form::try_shrink_to_fit(&mut values) {
                        let _ = self.release_bytes(next);
                        return Err(cause);
                    }
                    return self.remove(old);
                }
                let mut replacement = Vec::new();
                let moved = (|| {
                    self.reserve(&mut replacement, values.len())?;
                    let count = values.len();
                    #[expect(
                        clippy::iter_with_drain,
                        reason = "Drain retains the original Vec allocation until release_vec destroys and refunds it through the same account."
                    )]
                    let mut pending = values.drain(..);
                    for _ in 0..count {
                        self.storage.checkpoint(1)?;
                        // The drain spans exactly the recorded original
                        // length; each iteration consumes one element.
                        replacement.push(pending.next().expect("recorded drain length"));
                    }
                    Ok::<_, StorageError>(())
                })();
                if let Err(cause) = moved {
                    let _ = self.release_vec(replacement);
                    return Err(cause);
                }
                let original = core::mem::replace(&mut values, replacement);
                self.release_vec(original)?;
            }
            if progress {
                self.storage.checkpoint(0)?;
            }
            Ok::<_, StorageError>(())
        })();
        if let Err(cause) = prepared {
            let _ = self.release_vec(values);
            return Err(cause);
        }
        // Exact capacity equals length, so this conversion reallocates nothing.
        Ok(values.into_boxed_slice())
    }

    /// Append one value after admitting and fallibly allocating any buffer growth.
    ///
    /// # Errors
    /// Returns checked layout overflow, admission refusal or allocator refusal.
    pub fn push<T>(&mut self, values: &mut Vec<T>, value: T) -> Result<(), StorageError> {
        self.reserve_for_push(values)?;
        if self.storage.progress_enabled() {
            self.storage.checkpoint(1)?;
        }
        values.push(value);
        Ok(())
    }

    /// Append a copyable value with bounded relocation through this account.
    /// The original buffer survives a refused replacement copy unchanged.
    ///
    /// # Errors
    /// Returns the first progress, layout, allocation, admission or refund refusal.
    /// A refund refusal after replacement leaves the appended value in the new
    /// buffer and may retain a conservative grant for the destroyed old buffer.
    ///
    /// ```
    /// use thin_rust_allocation::{Memory, Resident, StorageError};
    /// let mut storage = Resident;
    /// let mut memory = Memory::new(&mut storage);
    /// let mut ids = Vec::new();
    /// memory.push_copy_with_progress(&mut ids, 7_u32)?;
    /// assert_eq!(ids, [7]);
    /// memory.release_vec(ids)?;
    /// # Ok::<(), StorageError>(())
    /// ```
    pub fn push_copy_with_progress<T: Copy>(
        &mut self,
        values: &mut Vec<T>,
        value: T,
    ) -> Result<(), StorageError> {
        if !self.storage.progress_enabled() {
            return self.push(values, value);
        }
        self.storage.checkpoint(0)?;
        if values.len() < values.capacity() {
            self.storage.checkpoint(1)?;
            values.push(value);
            return Ok(());
        }
        let required = values
            .len()
            .checked_add(1)
            .ok_or(StorageError::SizeOverflow)?;
        let capacity = growth_capacity::<T>(values.capacity(), required)?;
        let mut replacement = Vec::new();
        let copied = (|| {
            self.reserve(&mut replacement, capacity)?;
            for &pending in values.iter() {
                self.storage.checkpoint(1)?;
                replacement.push(pending);
            }
            self.storage.checkpoint(1)?;
            replacement.push(value);
            Ok(())
        })();
        if let Err(error) = copied {
            let _ = self.release_vec(replacement);
            return Err(error);
        }
        self.release_vec(core::mem::replace(values, replacement))
    }

    /// Grow a native binary heap through the same admitted vector home.
    /// Admission and allocation refusal leave the original entries untouched.
    /// Successful replacement destroys the old buffer before refunding it. Where
    /// the account refuses that refund, the heap keeps its entries in the new
    /// buffer, and `value` is destroyed.
    ///
    /// # Errors
    /// Returns checked layout, admission, allocator or refund refusal.
    pub fn push_heap<T: Ord>(
        &mut self,
        heap: &mut alloc::collections::BinaryHeap<T>,
        value: T,
    ) -> Result<(), StorageError> {
        if let Some((_, previous)) = heap_insertion_layout(heap)? {
            let required = heap
                .len()
                .checked_add(1)
                .ok_or(StorageError::SizeOverflow)?;
            let capacity = growth_capacity::<T>(heap.capacity(), required)?;
            let mut replacement = Vec::new();
            self.reserve(&mut replacement, capacity)?;
            let mut original = core::mem::take(heap).into_vec();
            replacement.append(&mut original);
            drop(original);
            *heap = alloc::collections::BinaryHeap::from(replacement);
            self.release_bytes(previous)?;
        }
        heap.push(value);
        Ok(())
    }

    /// Destroy the heap entries and backing buffer before refunding its layout.
    /// Element payloads keep their independent original ownership.
    ///
    /// # Errors
    /// Returns checked layout, unbalanced accounting or refund refusal.
    pub fn release_heap<T: Ord>(
        &mut self,
        heap: alloc::collections::BinaryHeap<T>,
    ) -> Result<(), StorageError> {
        self.release_vec(heap.into_vec())
    }

    /// Admit amortized vector growth before constructing the value to append.
    ///
    /// # Errors
    /// Returns checked layout overflow, admission refusal or allocator refusal.
    pub fn reserve_for_push<T>(&mut self, values: &mut Vec<T>) -> Result<(), StorageError> {
        let required = values
            .len()
            .checked_add(1)
            .ok_or(StorageError::SizeOverflow)?;
        if required > values.capacity() {
            let capacity = growth_capacity::<T>(values.capacity(), required)?;
            self.reserve(values, capacity)?;
        }
        Ok(())
    }

    /// Stably sort admitted payload slots through native admitted index buffers.
    /// Original indices break comparison ties; the unstable index sorter itself
    /// allocates nothing. Payloads stay in their original array throughout. A
    /// refusal before the first move leaves their order and refunds both buffers.
    /// A refusal of the last refund returns its error with the values already sorted.
    ///
    /// # Errors
    /// Returns checked index layout, allocator or original admission refusal.
    pub fn sort_by<T>(
        &mut self,
        values: &mut [T],
        mut compare: impl FnMut(&T, &T) -> core::cmp::Ordering,
    ) -> Result<(), StorageError> {
        if values.len() < 2 {
            return Ok(());
        }
        self.scope(|memory| {
            let mut order = Vec::new();
            memory.reserve(&mut order, values.len())?;
            order.extend(0..values.len());
            order.sort_unstable_by(|a, b| compare(&values[*a], &values[*b]).then(a.cmp(b)));
            let mut destinations = Vec::new();
            memory.reserve(&mut destinations, values.len())?;
            destinations.resize(values.len(), 0);
            for (destination, original) in order.iter().copied().enumerate() {
                destinations[original] = destination;
            }
            memory.release_vec(order)?;
            for first in 0..values.len() {
                while destinations[first] != first {
                    let next = destinations[first];
                    values.swap(first, next);
                    destinations.swap(first, next);
                }
            }
            memory.release_vec(destinations)
        })
    }

    /// Collect native values through the same fallible vector growth home.
    /// Payloads supplied by the iterator retain their original admission.
    ///
    /// # Errors
    /// Returns checked layout, admission or physical allocation refusal.
    pub fn collect<T>(
        &mut self,
        values: impl IntoIterator<Item = T>,
    ) -> Result<Vec<T>, StorageError> {
        self.try_map(values, |value, _| Ok(value))
    }

    /// Map a source through one fallible admitted array and element factory.
    /// Its known extent is reserved before the first payload birth; uncertain
    /// extents use the same native amortized growth. Partial values die before
    /// failure cleanup. Retained element and error payloads keep their own owners.
    /// `make` runs in the scope of the map and follows the rule of
    /// [`try_scope`](Self::try_scope): it may grow or release only what it made.
    ///
    /// # Errors
    /// Returns the first element error, layout, admission or allocator refusal.
    pub fn try_map<T, U, E: From<StorageError>>(
        &mut self,
        values: impl IntoIterator<Item = T>,
        mut make: impl FnMut(T, &mut Self) -> Result<U, E>,
    ) -> Result<Vec<U>, E> {
        self.try_scope(|memory| {
            let values = values.into_iter();
            let mut output = Vec::new();
            memory.reserve(&mut output, values.size_hint().0)?;
            for value in values {
                memory.storage.checkpoint(1)?;
                memory.reserve_for_push(&mut output)?;
                output.push(make(value, memory)?);
            }
            Ok(output)
        })
    }

    /// Append native values without an infallible capacity-growth path.
    ///
    /// # Errors
    /// Returns checked layout, admission or physical allocation refusal.
    pub fn extend<T>(
        &mut self,
        output: &mut Vec<T>,
        values: impl IntoIterator<Item = T>,
    ) -> Result<(), StorageError> {
        for value in values {
            self.push(output, value)?;
        }
        Ok(())
    }

    /// Destroy a vector before releasing its original buffer's admission.
    /// Independently priced owned element payloads require their matching release;
    /// this method releases only the vector's concrete backing array layout.
    ///
    /// # Errors
    /// Returns layout overflow, an unbalanced live-byte invariant or refusal.
    pub fn release_vec<T>(&mut self, values: Vec<T>) -> Result<(), StorageError> {
        let bytes = Layout::array::<T>(values.capacity())
            .map_err(|_| StorageError::SizeOverflow)?
            .size();
        drop(values);
        self.remove(bytes)
    }

    /// Destroy an original vector and preserve the operation's first physical error.
    /// A refund refusal propagates when the operation succeeded. On an existing
    /// failure the original cause wins, while the original grant remains alive if
    /// its caller refuses shrink.
    ///
    /// # Errors
    /// Returns the operation's original error, otherwise its actual refund failure.
    pub fn release_vec_after<T, R>(
        &mut self,
        values: Vec<T>,
        result: Result<R, StorageError>,
    ) -> Result<R, StorageError> {
        let refund = self.release_vec(values);
        result.and_then(|value| refund.map(|()| value))
    }

    /// Destroy owned UTF-8 storage before releasing its original buffer admission.
    ///
    /// # Errors
    /// Returns an unbalanced live-byte invariant or the caller's refusal marker.
    pub fn release_string(&mut self, text: String) -> Result<(), StorageError> {
        let bytes = text.capacity();
        drop(text);
        self.remove(bytes)
    }

    /// Replace UTF-8 storage while old and new allocations both remain admitted.
    /// The old text survives admission or allocator refusal unchanged.
    ///
    /// # Errors
    /// Returns checked layout overflow, admission refusal or allocator refusal.
    #[inline]
    pub fn reserve_string(
        &mut self,
        text: &mut String,
        required: usize,
    ) -> Result<(), StorageError> {
        if required <= text.capacity() {
            return Ok(());
        }
        self.grow_string(text, required)
    }

    /// Replace or resize the buffer. It stands apart so that an append within the
    /// capacity stays small enough to be inlined.
    #[inline(never)]
    fn grow_string(&mut self, text: &mut String, required: usize) -> Result<(), StorageError> {
        let next = Layout::array::<u8>(required)
            .map_err(|_| StorageError::SizeOverflow)?
            .size();
        let old = text.capacity();
        self.add(next)?;
        if !self.storage.progress_enabled() && text.len() >= IN_PLACE {
            // As for a vector: the allocator may grow this buffer in place.
            if text.try_reserve_exact(required - text.len()).is_err() {
                let _ = self.release_bytes(next);
                return Err(StorageError::AllocationFailed);
            }
            if text.capacity() != required {
                drop(core::mem::take(text));
                let _ = self.release_bytes(next);
                let _ = self.release_bytes(old);
                return Err(StorageError::SizeOverflow);
            }
            return self.remove(old);
        }
        let mut replacement = String::new();
        if replacement.try_reserve_exact(required).is_err() {
            drop(replacement);
            let _ = self.release_bytes(next);
            return Err(StorageError::AllocationFailed);
        }
        if replacement.capacity() != required {
            drop(replacement);
            let _ = self.release_bytes(next);
            return Err(StorageError::SizeOverflow);
        }
        if self.storage.progress_enabled() {
            let copied = (|| {
                let mut start = 0;
                while start < text.len() {
                    let mut end = start.saturating_add(256).min(text.len());
                    while !text.is_char_boundary(end) {
                        end -= 1;
                    }
                    self.storage.checkpoint((end - start) as u64)?;
                    replacement.push_str(&text[start..end]);
                    start = end;
                }
                Ok::<_, StorageError>(())
            })();
            if let Err(cause) = copied {
                let _ = self.release_string(replacement);
                return Err(cause);
            }
        } else {
            replacement.push_str(text);
        }
        drop(core::mem::replace(text, replacement));
        self.remove(old)
    }

    /// Append borrowed UTF-8 after admitting any amortized buffer growth.
    /// The original text survives every refusal unchanged: of the account, of the
    /// allocator and of any progress step. Its buffer may have grown by then and
    /// stays admitted.
    /// Its nonempty buffer must already belong to this memory's live total.
    ///
    /// # Errors
    /// Returns checked layout overflow, or the first refusal of the admission, the
    /// allocator or a progress step.
    #[inline]
    pub fn push_str(&mut self, text: &mut String, suffix: &str) -> Result<(), StorageError> {
        let required = text
            .len()
            .checked_add(suffix.len())
            .ok_or(StorageError::SizeOverflow)?;
        if required > text.capacity() {
            let capacity = growth_capacity::<u8>(text.capacity(), required)?;
            self.reserve_string(text, capacity)?;
        }
        if self.storage.progress_enabled() {
            return self.append_in_steps(text, suffix);
        }
        text.push_str(suffix);
        Ok(())
    }

    /// Append within the capacity, asking before each piece of at most 256 bytes.
    /// It stands apart so that an append without progress stays small.
    #[inline(never)]
    fn append_in_steps(&mut self, text: &mut String, suffix: &str) -> Result<(), StorageError> {
        let original = text.len();
        let mut start = 0;
        while start < suffix.len() {
            let mut end = start.saturating_add(256).min(suffix.len());
            while !suffix.is_char_boundary(end) {
                end -= 1;
            }
            if let Err(refusal) = self.storage.checkpoint((end - start) as u64) {
                text.truncate(original);
                return Err(refusal);
            }
            text.push_str(&suffix[start..end]);
            start = end;
        }
        Ok(())
    }

    /// Append UTF-8 with bounded progress checks through the original account.
    /// A refusal at any step leaves the text as [`push_str`](Self::push_str) states.
    ///
    /// # Errors
    /// Returns the first physical or progress refusal.
    pub fn push_str_with_progress(
        &mut self,
        text: &mut String,
        suffix: &str,
    ) -> Result<(), StorageError> {
        self.push_str(text, suffix)
    }

    /// Append one scalar after admitting any physical UTF-8 buffer growth.
    ///
    /// # Errors
    /// Returns checked layout overflow, admission refusal or allocator refusal.
    pub fn push_char(&mut self, text: &mut String, ch: char) -> Result<(), StorageError> {
        let mut utf8 = [0; 4];
        self.push_str(text, ch.encode_utf8(&mut utf8))
    }

    /// Append through a writer over [`TextOut`](crate::TextOut), admitting physical growth
    /// before allocation and retaining the first failed fragment's cause.
    ///
    /// # Errors
    /// Returns checked layout overflow, admission refusal or allocator refusal.
    pub fn append_text(
        &mut self,
        text: &mut String,
        emit: impl FnOnce(&mut dyn crate::TextOut),
    ) -> Result<(), StorageError> {
        let mut sink = FormatSink {
            memory: self,
            text,
            failure: None,
            progress: false,
        };
        emit(&mut sink);
        sink.failure.map_or(Ok(()), Err)
    }

    /// Render borrowed native fields once, admitting each actual UTF-8 growth
    /// before allocation. The Display implementation must itself allocate no
    /// payload storage; this sink owns the rendered destination. A failure
    /// destroys the partial text and refunds it.
    ///
    /// # Errors
    /// Preserves physical failures, also where the Display implementation hides
    /// them, and distinguishes a formatter's own failure.
    pub fn format(&mut self, value: &(impl fmt::Display + ?Sized)) -> Result<String, StorageError> {
        self.format_native(value, false)
    }

    /// Format native payload text with bounded progress checks on each write.
    /// Native error construction stays governed until its payload is ready;
    /// no caller publication poll is added after a returned native failure.
    /// # Errors
    /// Returns the original formatting, storage or progress refusal.
    pub fn format_with_progress(
        &mut self,
        value: &(impl fmt::Display + ?Sized),
    ) -> Result<String, StorageError> {
        self.format_native(value, true)
    }

    fn format_native(
        &mut self,
        value: &(impl fmt::Display + ?Sized),
        progress: bool,
    ) -> Result<String, StorageError> {
        use core::fmt::Write;
        let mut text = String::new();
        let mut sink = FormatSink {
            memory: self,
            text: &mut text,
            failure: None,
            progress,
        };
        let written = write!(&mut sink, "{value}");
        // An implementation may ignore the refusal of its writer.
        let cause = match (sink.failure, written) {
            (None, Ok(())) => return Ok(text),
            (Some(refusal), _) => refusal,
            (None, Err(_)) => StorageError::FormattingFailed,
        };
        let _ = self.release_string(text);
        Err(cause)
    }

    /// Copy borrowed text into an admitted, fallibly allocated UTF-8 destination.
    ///
    /// # Errors
    /// Returns checked layout overflow, admission refusal or allocator refusal.
    pub fn string(&mut self, input: &str) -> Result<String, StorageError> {
        string_with_reserve(input, |text, required| self.reserve_string(text, required))
    }
    /// Copy native source text through bounded progress counting points.
    /// This includes necessary diagnostic text that must be constructed before
    /// a native refusal can be published to its caller.
    ///
    /// # Errors
    /// Returns the first inline work/storage refusal before its next operation.
    #[expect(
        clippy::expect_used,
        clippy::missing_panics_doc,
        reason = "a step of at most 256 bytes fits a u64"
    )]
    pub fn string_with_progress(&mut self, input: &str) -> Result<String, StorageError> {
        if !self.storage.progress_enabled() {
            return self.string(input);
        }
        self.scope(|memory| {
            memory.admission_mut().checkpoint(0)?;
            let mut text = String::new();
            memory.reserve_string(&mut text, input.len())?;
            let mut at = 0;
            while at < input.len() {
                let mut end = at.saturating_add(256).min(input.len());
                while !input.is_char_boundary(end) {
                    end -= 1;
                }
                memory
                    .admission_mut()
                    .checkpoint(u64::try_from(end - at).expect("bounded source copy"))?;
                text.push_str(&input[at..end]);
                at = end;
            }
            Ok(text)
        })
    }
}

impl<S: Admission + ?Sized> fmt::Debug for Memory<'_, S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Memory")
            .field("live_bytes", &self.live)
            .finish_non_exhaustive()
    }
}

struct FormatSink<'m, 'a, S: Admission + ?Sized> {
    memory: &'m mut Memory<'a, S>,
    text: &'m mut String,
    failure: Option<StorageError>,
    progress: bool,
}

impl<S: Admission + ?Sized> fmt::Write for FormatSink<'_, '_, S> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        if self.failure.is_some() {
            return Err(fmt::Error);
        }
        let result = if self.progress {
            self.memory.push_str_with_progress(self.text, text)
        } else {
            self.memory.push_str(self.text, text)
        };
        result.map_err(|failure| {
            self.failure = Some(failure);
            fmt::Error
        })
    }
}

impl<S: Admission + ?Sized> crate::TextOut for FormatSink<'_, '_, S> {
    fn push_str(&mut self, text: &str) {
        // TextOut records failures in its sink; append_text returns that cause.
        let _ = fmt::Write::write_str(self, text);
    }

    fn push(&mut self, ch: char) {
        let mut utf8 = [0; 4];
        crate::TextOut::push_str(self, ch.encode_utf8(&mut utf8));
    }

    fn failed(&self) -> bool {
        self.failure.is_some()
    }
}

#[cfg(test)]
mod resumed_memory_regressions {
    use alloc::format;
    use alloc::rc::Rc;
    use alloc::string::ToString;
    use alloc::vec::Vec;
    use core::cell::Cell;
    use core::sync::atomic::{AtomicUsize, Ordering};
    use std::panic::{AssertUnwindSafe, catch_unwind};

    use super::{Admission, Memory, StorageError};
    use crate::Resident;

    /// Asks for progress and ends the second step with a refusal or a panic.
    struct Second {
        calls: u32,
        end: Option<bool>,
    }
    impl Admission for Second {
        fn progress_enabled(&self) -> bool {
            true
        }
        fn checkpoint(&mut self, _: u64) -> Result<(), StorageError> {
            self.calls += 1;
            match self.end {
                Some(panics) if self.calls == 2 => {
                    assert!(!panics, "injected progress panic");
                    Err(StorageError::AdmissionFailed)
                }
                _ => Ok(()),
            }
        }
        fn resize(&mut self, _: usize) -> Result<(), StorageError> {
            Ok(())
        }
    }

    /// Cancellation and unwinding during relocation retain one payload owner;
    /// successful relocation transfers that owner without duplicating drops.
    #[test]
    #[expect(
        clippy::items_after_statements,
        reason = "each payload stands beside its part of the case"
    )]
    fn relocation_preserves_owning_payloads_across_refusal_and_unwind() {
        struct Payload(Rc<Cell<usize>>);
        impl Drop for Payload {
            fn drop(&mut self) {
                self.0.set(self.0.get() + 1);
            }
        }
        let drops = Rc::new(Cell::new(0));
        let mut source: Vec<_> = (0..100).map(|_| Payload(Rc::clone(&drops))).collect();
        let pointer = source.as_ptr();
        let capacity = source.len() + 17;
        let bytes = source.capacity() * size_of::<Payload>();
        for end in [Some(false), Some(true), None] {
            let mut account = Second { calls: 0, end };
            let mut memory = Memory::resume(&mut account, bytes);
            let moved = catch_unwind(AssertUnwindSafe(|| memory.reserve(&mut source, capacity)));
            match end {
                Some(true) => assert!(moved.is_err()),
                Some(false) => assert_eq!(moved.unwrap(), Err(StorageError::AdmissionFailed)),
                None => assert_eq!(moved.unwrap(), Ok(())),
            }
            if end.is_some() {
                assert_eq!((source.as_ptr(), source.capacity()), (pointer, 100));
            }
            assert_eq!((source.len(), drops.get()), (100, 0));
        }
        let destination = source;
        assert_eq!(destination.len(), 100);
        assert_eq!(drops.get(), 0);
        let mut resident = Resident;
        let mut memory =
            Memory::resume(&mut resident, destination.capacity() * size_of::<Payload>());
        let frozen = memory.boxed_slice(destination).unwrap();
        assert_eq!(frozen.len(), 100);
        assert_eq!(memory.admitted_bytes(), 100 * size_of::<Payload>());
        assert_eq!(drops.get(), 0);
        drop(frozen);
        memory.release_bytes(100 * size_of::<Payload>()).unwrap();
        assert_eq!(memory.admitted_bytes(), 0);
        assert_eq!(drops.get(), 100);

        let empty = Vec::<Payload>::with_capacity(17);
        let mut memory = Memory::resume(&mut resident, empty.capacity() * size_of::<Payload>());
        let frozen = memory.boxed_slice(empty).unwrap();
        assert!(frozen.is_empty());
        assert_eq!(memory.admitted_bytes(), 0);
        drop(frozen);
        assert_eq!(drops.get(), 100);

        static ZST_DROPS: AtomicUsize = AtomicUsize::new(0);
        struct ZeroSized;
        impl Drop for ZeroSized {
            fn drop(&mut self) {
                ZST_DROPS.fetch_add(1, Ordering::Relaxed);
            }
        }
        let mut zero_sized = Vec::new();
        zero_sized.resize_with(3, || ZeroSized);
        let mut memory = Memory::new(&mut resident);
        let frozen = memory.boxed_slice(zero_sized).unwrap();
        assert_eq!(frozen.len(), 3);
        assert_eq!(memory.admitted_bytes(), 0);
        drop(frozen);
        assert_eq!(ZST_DROPS.load(Ordering::Relaxed), 3);
    }

    #[test]
    fn capacity_counts_preserve_full_width_numeric_identity_without_wide_alignment() {
        use crate::CapacityError;
        use core::hash::{Hash, Hasher};
        use thin_rust_fixed_hash::FixedHasher;

        const MAXIMUM: CapacityError = CapacityError::new("records", u128::MAX, u128::MAX);
        const COUNT: u128 = MAXIMUM.attempted();
        const LIMIT: u128 = MAXIMUM.limit();
        assert_eq!((COUNT, LIMIT), (u128::MAX, u128::MAX));
        assert!(align_of::<CapacityError>() <= align_of::<u64>());
        for attempted in [0, u128::from(u64::MAX) + 1, u128::MAX] {
            for limit in [0, u128::from(u64::MAX), u128::MAX] {
                let error = CapacityError::new("records", attempted, limit);
                assert_eq!(error.attempted(), attempted);
                assert_eq!(error.limit(), limit);
                assert_eq!(
                    format!("{error:?}"),
                    format!(
                        "CapacityError {{ space: \"records\", attempted: {attempted}, limit: {limit} }}"
                    )
                );
                assert_eq!(
                    error.to_string(),
                    format!(
                        "{} capacity exhausted: attempted {attempted}, limit {limit}",
                        error.space
                    )
                );
                let mut observed = FixedHasher::default();
                error.hash(&mut observed);
                let mut original = FixedHasher::default();
                error.space.hash(&mut original);
                attempted.hash(&mut original);
                limit.hash(&mut original);
                assert_eq!(observed.finish(), original.finish());
                assert_eq!(
                    CapacityError::check(error.space, attempted, limit),
                    if attempted > limit {
                        Err(error)
                    } else {
                        Ok(())
                    }
                );
            }
        }
    }

    #[derive(Default)]
    struct OriginalGrant {
        live: usize,
        limit: usize,
        attempted: usize,
    }
    impl Admission for OriginalGrant {
        fn resize(&mut self, live: usize) -> Result<(), StorageError> {
            self.attempted = live;
            if live > self.limit {
                return Err(StorageError::AdmissionFailed);
            }
            self.live = live;
            Ok(())
        }
    }

    #[test]
    #[cfg(target_pointer_width = "64")]
    #[cfg_attr(
        miri,
        ignore = "Miri aborts an allocation it cannot satisfy instead of returning a refusal"
    )]
    fn failed_array_allocation_refunds_only_the_replacement_layout() {
        let mut grant = OriginalGrant {
            limit: usize::MAX,
            ..OriginalGrant::default()
        };
        let mut original = Vec::<u8>::new();
        let mut memory = Memory::new(&mut grant);
        memory.reserve(&mut original, 13).unwrap();
        original.extend_from_slice(b"original");
        // A valid Layout whose native allocation cannot fit the address space.
        // Vec reports allocator refusal without an infallible allocation or OOM.
        let impossible = usize::try_from(isize::MAX).unwrap();
        assert_eq!(
            memory.reserve(&mut original, impossible),
            Err(StorageError::AllocationFailed)
        );
        assert_eq!(original, b"original");
        assert_eq!(original.capacity(), 13);
        assert_eq!(memory.admitted_bytes(), 13);
        assert_eq!(memory.admission_mut().live, 13);
        memory.reserve(&mut original, 32).unwrap();
        assert_eq!(original, b"original");
        assert_eq!(memory.admitted_bytes(), 32);
        memory.release_vec(original).unwrap();
        assert_eq!(memory.admitted_bytes(), 0);
    }

    #[test]
    fn resume_preserves_original_payload_during_refused_buffer_growth() {
        let mut grant = OriginalGrant {
            limit: 44,
            ..OriginalGrant::default()
        };
        let mut original = Vec::<u8>::new();
        let live = {
            let mut memory = Memory::new(&mut grant);
            memory
                .reserve(&mut original, 13)
                .expect("original admitted array");
            memory.admitted_bytes()
        };
        assert_eq!(live, 13);
        let mut next = Vec::<u8>::new();
        {
            let mut memory = Memory::resume(&mut grant, live);
            assert_eq!(
                memory.reserve(&mut next, 32),
                Err(StorageError::AdmissionFailed)
            );
            assert_eq!(memory.admitted_bytes(), live);
            assert_eq!(next.capacity(), 0, "refused before allocating replacement");
        }
        assert_eq!(
            grant.attempted, 45,
            "original and new requested layouts overlap"
        );
        assert_eq!(grant.live, 13, "original payload stayed covered");
        let mut memory = Memory::resume(&mut grant, live);
        memory
            .release_vec(original)
            .expect("payload dies before its original admission");
        assert_eq!(memory.admitted_bytes(), 0);
    }
}

#[cfg(test)]
mod original_scope_regressions {
    use core::cell::Cell;

    use super::{Admission, Memory, StorageError};

    struct DropWitness<'a>(&'a Cell<bool>);
    impl Drop for DropWitness<'_> {
        fn drop(&mut self) {
            self.0.set(true);
        }
    }
    struct Grant<'a> {
        live: usize,
        scope_floor: usize,
        destroyed: &'a Cell<bool>,
    }
    impl Admission for Grant<'_> {
        fn resize(&mut self, next: usize) -> Result<(), StorageError> {
            if next < self.live && next == self.scope_floor {
                assert!(
                    self.destroyed.get(),
                    "the original child allocation must die before its grant is released"
                );
            }
            self.live = next;
            Ok(())
        }
    }

    #[test]
    fn native_failed_child_dies_before_refund_without_releasing_parent() {
        let destroyed = Cell::new(false);
        let mut grant = Grant {
            live: 0,
            scope_floor: 0,
            destroyed: &destroyed,
        };
        let mut memory = Memory::new(&mut grant);
        let parent = memory.string("original parent payload").unwrap();
        let parent_bytes = memory.admitted_bytes();
        memory.admission_mut().scope_floor = parent_bytes;
        let overflow_padding = usize::MAX - parent_bytes;
        memory.add_bytes(overflow_padding).unwrap();
        let Err((original, cause)) = memory.boxed_retaining(DropWitness(&destroyed)) else {
            panic!("the checked box layout must overflow");
        };
        assert_eq!(cause, StorageError::SizeOverflow);
        assert!(
            !destroyed.get(),
            "refused box returns its original live payload"
        );
        drop(original);
        assert!(destroyed.get());
        memory.release_bytes(overflow_padding).unwrap();
        assert_eq!(memory.admitted_bytes(), parent_bytes);
        destroyed.set(false);

        let result: Result<(), StorageError> = memory.scope(|memory| {
            let _child = memory.boxed(DropWitness(&destroyed))?;
            let _text = memory.string("temporary original child string")?;
            Err(StorageError::AllocationFailed)
        });
        assert_eq!(result, Err(StorageError::AllocationFailed));
        assert!(destroyed.get());
        assert_eq!(memory.admitted_bytes(), parent_bytes);
        assert_eq!(parent, "original parent payload");
        memory.admission_mut().scope_floor = 0;
        memory.release_string(parent).unwrap();
        assert_eq!(memory.admitted_bytes(), 0);
    }

    #[test]
    fn native_success_keeps_original_output_grant_after_scope_returns() {
        let destroyed = Cell::new(true);
        let mut grant = Grant {
            live: 0,
            scope_floor: 0,
            destroyed: &destroyed,
        };
        let mut memory = Memory::new(&mut grant);
        let output = memory
            .scope(|memory| memory.string("successful original payload"))
            .unwrap();
        assert_eq!(memory.admitted_bytes(), output.capacity());
        memory.release_string(output).unwrap();
        assert_eq!(memory.admitted_bytes(), 0);
    }
}

#[cfg(test)]
mod original_failure_cleanup_regressions {
    use alloc::vec::Vec;
    use core::cell::Cell;

    use super::{Admission, Memory, StorageError};

    struct Payload<'a> {
        destroyed: &'a Cell<bool>,
    }
    impl Drop for Payload<'_> {
        fn drop(&mut self) {
            self.destroyed.set(true);
        }
    }
    struct RefuseShrink<'a> {
        destroyed: &'a Cell<bool>,
        live: usize,
        attempted: Option<usize>,
    }
    impl Admission for RefuseShrink<'_> {
        fn resize(&mut self, next: usize) -> Result<(), StorageError> {
            if next < self.live {
                assert!(
                    self.destroyed.get(),
                    "original payload dies before the refund callback"
                );
                self.attempted = Some(next);
                return Err(StorageError::AdmissionFailed);
            }
            self.live = next;
            Ok(())
        }
    }

    #[test]
    fn native_scope_preserves_checked_layout_failure_when_shrink_refuses() {
        let destroyed = Cell::new(false);
        let mut storage = RefuseShrink {
            destroyed: &destroyed,
            live: 0,
            attempted: None,
        };
        let (baseline, surviving, result) = {
            let mut memory = Memory::new(&mut storage);
            let parent = memory.string("parent").unwrap();
            let baseline = memory.admitted_bytes();
            let result: Result<(), StorageError> = memory.scope(|memory| {
                let mut children = Vec::new();
                memory.push(
                    &mut children,
                    Payload {
                        destroyed: &destroyed,
                    },
                )?;
                let mut impossible = Vec::<u64>::new();
                memory.reserve(&mut impossible, usize::MAX)?;
                Ok(())
            });
            assert_eq!(parent, "parent", "original outside payload remains intact");
            let surviving = memory.admitted_bytes();
            drop(parent);
            (baseline, surviving, result)
        };
        assert_eq!(
            result,
            Err(StorageError::SizeOverflow),
            "first concrete native layout error remains authoritative"
        );
        assert!(destroyed.get());
        assert_eq!(storage.attempted, Some(baseline));
        assert_eq!(
            storage.live, surviving,
            "failed shrink retains the original grant rather than releasing it early"
        );
    }

    #[test]
    fn array_refund_preserves_original_error_after_destroying_actual_elements() {
        let destroyed = Cell::new(false);
        let mut storage = RefuseShrink {
            destroyed: &destroyed,
            live: 0,
            attempted: None,
        };
        let result = {
            let mut memory = Memory::new(&mut storage);
            let mut values = Vec::new();
            memory
                .push(
                    &mut values,
                    Payload {
                        destroyed: &destroyed,
                    },
                )
                .unwrap();
            let mut impossible = Vec::<u64>::new();
            let original = memory.reserve(&mut impossible, usize::MAX);
            memory.release_vec_after(values, original)
        };
        assert_eq!(result, Err(StorageError::SizeOverflow));
        assert!(destroyed.get());
        assert_eq!(storage.attempted, Some(0));
    }

    #[test]
    fn array_refund_failure_is_hard_when_original_operation_succeeded() {
        let destroyed = Cell::new(false);
        let mut storage = RefuseShrink {
            destroyed: &destroyed,
            live: 0,
            attempted: None,
        };
        let result = {
            let mut memory = Memory::new(&mut storage);
            let mut values = Vec::new();
            memory
                .push(
                    &mut values,
                    Payload {
                        destroyed: &destroyed,
                    },
                )
                .unwrap();
            memory.release_vec_after(values, Ok(37))
        };
        assert_eq!(result, Err(StorageError::AdmissionFailed));
        assert!(destroyed.get());
        assert_eq!(storage.attempted, Some(0));
    }
}
