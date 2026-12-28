// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The base form of every owner, in safe code.
//!
//! A payload stands in storage of its own, which is reserved with a typed
//! refusal. The standard shared pointer counts the owners of that storage, and
//! its control block is allocated without a refusal. The public types hold these
//! forms and add no second one.

use alloc::boxed::Box;
use alloc::collections::TryReserveError;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::ops::Deref;
use core::sync::atomic::{Ordering, fence};

use crate::{SharedAllocError, SharedCloneError, StorageError};

/// Reserve the storage of exactly one element before its value exists.
fn reserve_one<T>() -> Result<Vec<T>, TryReserveError> {
    let mut storage = Vec::new();
    storage.try_reserve_exact(1)?;
    if size_of::<T>() != 0 && storage.capacity() != 1 {
        // The contract promises at least one element. More would make the
        // conversion to a box reallocate without a refusal, so this asks for
        // an extent that no allocator serves and returns that typed refusal.
        storage.try_reserve_exact(usize::MAX)?;
    }
    Ok(storage)
}

/// Fill reserved storage and freeze it without a second allocation.
fn fill_one<T>(mut storage: Vec<T>, value: T) -> Box<[T; 1]> {
    storage.push(value);
    storage
        .into_boxed_slice()
        .try_into()
        .unwrap_or_else(|_| unreachable!("one element was inserted"))
}

/// Move the value out and free its storage, in that order.
#[expect(clippy::boxed_local, reason = "the box is freed here")]
fn unbox<T>(storage: Box<[T; 1]>) -> T {
    let [value] = *storage;
    value
}

pub(crate) fn try_boxed_one_retaining<T>(value: T) -> Result<Box<[T; 1]>, (T, TryReserveError)> {
    match reserve_one() {
        Ok(storage) => Ok(fill_one(storage, value)),
        Err(cause) => Err((value, cause)),
    }
}

/// Box one value behind a reservation of the same layout.
///
/// Safe code cannot turn the storage of a `Box<[T; 1]>` into a `Box<T>`. The
/// reservation reports the refusal, then gives its storage back, and the box
/// asks for the same layout again. The process stops only where the allocator
/// refuses that second request.
pub(crate) fn try_boxed_retaining<T>(value: T) -> Result<Box<T>, (T, TryReserveError)> {
    match reserve_one::<T>() {
        // Without the opaque use the optimizer removes the unused reservation
        // together with its refusal.
        Ok(storage) => drop(core::hint::black_box(storage)),
        Err(cause) => return Err((value, cause)),
    }
    Ok(Box::new(value))
}

/// Move a vector into storage of exactly its length.
/// A refusal leaves the original vector and its storage unchanged.
pub(crate) fn try_shrink_to_fit<T>(values: &mut Vec<T>) -> Result<(), StorageError> {
    if size_of::<T>() == 0 || values.capacity() == values.len() {
        return Ok(());
    }
    let mut exact = Vec::new();
    if exact.try_reserve_exact(values.len()).is_err() {
        return Err(StorageError::AllocationFailed);
    }
    if exact.capacity() != values.len() {
        return Err(StorageError::SizeOverflow);
    }
    exact.append(values);
    *values = exact;
    Ok(())
}

/// Refuse one more owner at half of the greatest count.
fn admit_clone(count: usize) -> Result<(), SharedCloneError> {
    if count >= usize::MAX / 2 {
        return Err(SharedCloneError);
    }
    Ok(())
}

/// Storage that one owner destroys at a time of its choice.
trait Storage {
    /// Free the storage, then destroy what it held.
    fn destroy(self);
}

impl<T> Storage for Box<[T; 1]> {
    fn destroy(self) {
        drop(unbox(self));
    }
}

/// The storage of a value, which is free before the value is destroyed. A value
/// that refunds an account does it for storage that no longer exists.
struct Kept<S: Storage>(Option<S>);

impl<S: Storage> Kept<S> {
    fn storage(&self) -> &S {
        match &self.0 {
            Some(storage) => storage,
            None => unreachable!("the storage goes only when it is dropped"),
        }
    }
}

impl<S: Storage> Drop for Kept<S> {
    fn drop(&mut self) {
        if let Some(storage) = self.0.take() {
            storage.destroy();
        }
    }
}

/// Count one more owner.
///
/// The refusal and the count are two steps. Threads that race for the last place can
/// pass the limit by one, and the clone after that stops the process.
fn share<S>(owner: &Arc<S>) -> Result<Arc<S>, SharedCloneError> {
    admit_clone(Arc::strong_count(owner))?;
    Ok(Arc::clone(owner))
}

/// A counted value in fallibly reserved storage.
pub(crate) struct Block<T>(Arc<Kept<Box<[T; 1]>>>);

impl<T> Block<T> {
    pub(crate) fn try_new_with(factory: impl FnOnce() -> T) -> Result<Self, SharedAllocError> {
        let Ok(storage) = reserve_one() else {
            return Err(SharedAllocError);
        };
        Ok(Self(Arc::new(Kept(Some(fill_one(storage, factory()))))))
    }

    pub(crate) fn same(left: &Self, right: &Self) -> bool {
        Arc::ptr_eq(&left.0, &right.0)
    }

    pub(crate) fn count(&self) -> usize {
        let count = Arc::strong_count(&self.0);
        // Pairs with the release of every owner that is gone from the count.
        fence(Ordering::Acquire);
        count
    }

    pub(crate) fn try_clone(&self) -> Result<Self, SharedCloneError> {
        share(&self.0).map(Self)
    }

    pub(crate) fn get_mut(&mut self) -> Option<&mut T> {
        let [value] = &mut **Arc::get_mut(&mut self.0)?.0.as_mut()?;
        Some(value)
    }
}

impl<T> Deref for Block<T> {
    type Target = T;
    fn deref(&self) -> &T {
        let [value] = &**self.0.storage();
        value
    }
}

/// The choice of a descendant, made again for each borrow.
type Select<T, U> = dyn for<'a> Fn(&'a T) -> &'a U + Send + Sync;

/// Give a closure the signature of a selection, which inference does not find.
fn selection<T, U>(
    select: impl for<'a> Fn(&'a T) -> &'a U + Send + Sync + 'static,
) -> Arc<Select<T, U>> {
    Arc::new(select)
}

/// A descendant of a counted value, selected again for each borrow.
pub(crate) struct View<T, U> {
    owner: Block<T>,
    select: Arc<Select<T, U>>,
}

impl<T, U> View<T, U> {
    pub(crate) fn new(
        owner: Block<T>,
        select: impl for<'a> Fn(&'a T) -> &'a U + Send + Sync + 'static,
    ) -> Self {
        // A selection that panics does it here, before a view exists.
        let _ = select(&owner);
        Self {
            owner,
            select: selection(select),
        }
    }

    pub(crate) fn owner(&self) -> &Block<T> {
        &self.owner
    }

    #[expect(clippy::expect_used, reason = "the documented panic of a later borrow")]
    pub(crate) fn try_project<V>(
        &self,
        select: impl for<'a> Fn(&'a U) -> Option<&'a V> + Send + Sync + 'static,
    ) -> Result<Option<View<T, V>>, SharedCloneError>
    where
        T: 'static,
        U: 'static,
        V: 'static,
    {
        if select(self).is_none() {
            return Ok(None);
        }
        let parent = Arc::clone(&self.select);
        Ok(Some(View {
            owner: self.owner.try_clone()?,
            select: selection(move |payload| {
                select(parent(payload)).expect("a selection repeats its first answer")
            }),
        }))
    }

    pub(crate) fn try_clone(&self) -> Result<Self, SharedCloneError> {
        Ok(Self {
            owner: self.owner.try_clone()?,
            select: Arc::clone(&self.select),
        })
    }
}

impl<T, U> Deref for View<T, U> {
    type Target = U;
    fn deref(&self) -> &U {
        (self.select)(&self.owner)
    }
}

/// A value and the owner of its admission, whose type this trait erases.
trait Owned<V> {
    fn value(&self) -> &V;
    /// Free the storage, then destroy the value and at last its owner.
    fn release(self: Box<Self>);
}

/// A value that dies before the owner of its admission.
struct OwnedPayload<V, O> {
    value: V,
    _owner: O,
}

impl<V, O> Owned<V> for [OwnedPayload<V, O>; 1] {
    fn value(&self) -> &V {
        let [payload] = self;
        &payload.value
    }

    fn release(self: Box<Self>) {
        self.destroy();
    }
}

/// A payload whose owner has no visible type.
type Erased<V> = Box<dyn Owned<V> + Send + Sync>;

impl<V> Storage for Erased<V> {
    fn destroy(self) {
        self.release();
    }
}

/// A counted value beside an owner of an erased type.
pub(crate) struct OwnedBlock<V> {
    payload: Arc<Kept<Erased<V>>>,
    // Gives the handle the width that it has in every form, so that a caller who
    // charges an array of handles is refused at the same limit.
    _width: usize,
}

impl<V: Send + Sync + 'static> OwnedBlock<V> {
    pub(crate) fn try_new_with<O: Send + Sync + 'static>(
        factory: impl FnOnce() -> (V, O),
    ) -> Result<Self, SharedAllocError> {
        let Ok(storage) = reserve_one() else {
            return Err(SharedAllocError);
        };
        let (value, owner) = factory();
        let payload: Erased<V> = fill_one(
            storage,
            OwnedPayload {
                value,
                _owner: owner,
            },
        );
        Ok(Self {
            payload: Arc::new(Kept(Some(payload))),
            _width: 0,
        })
    }
}

impl<V> OwnedBlock<V> {
    pub(crate) fn try_clone(&self) -> Result<Self, SharedCloneError> {
        Ok(Self {
            payload: share(&self.payload)?,
            _width: 0,
        })
    }
}

impl<V> Deref for OwnedBlock<V> {
    type Target = V;
    fn deref(&self) -> &V {
        (**self.payload.storage()).value()
    }
}

/// All words of a destination and the count of those in use, lent to its sole owner.
/// The count never exceeds the words.
pub(crate) struct Lent<'a, T> {
    words: &'a mut [T],
    length: &'a mut usize,
}

impl<'a, T> Lent<'a, T> {
    pub(crate) fn new(words: &'a mut [T], length: &'a mut usize) -> Self {
        Self { words, length }
    }

    pub(crate) fn words(&mut self) -> &mut [T] {
        self.words
    }

    pub(crate) fn capacity(&self) -> usize {
        self.words.len()
    }

    pub(crate) fn set_length(&mut self, length: usize) {
        assert!(length <= self.capacity(), "admitted shared buffer capacity");
        *self.length = length;
    }

    pub(crate) fn used(&self) -> &[T] {
        &self.words[..*self.length]
    }

    pub(crate) fn into_used(self) -> &'a mut [T] {
        &mut self.words[..*self.length]
    }
}

/// The words of one shared destination, and how many of them are in use.
///
/// Every handle keeps the length. Only a sole owner changes it, so all handles
/// of one destination agree. The words are reserved with a refusal, and the vector
/// that holds them stands beside its counts in a block of its own.
pub(crate) struct Range<T> {
    words: Arc<Vec<T>>,
    length: usize,
}

impl<T: Copy> Range<T> {
    /// Make `buffers` empty destinations of `capacity` words and give each to `keep`.
    pub(crate) fn try_each(
        buffers: usize,
        capacity: usize,
        zero: T,
        mut keep: impl FnMut(Self),
    ) -> Result<(), SharedAllocError> {
        for _ in 0..buffers {
            let mut words = Vec::new();
            if words.try_reserve_exact(capacity).is_err() {
                return Err(SharedAllocError);
            }
            words.resize(capacity, zero);
            keep(Self {
                words: Arc::new(words),
                length: 0,
            });
        }
        Ok(())
    }

    pub(crate) fn capacity(&self) -> usize {
        self.words.len()
    }

    pub(crate) fn try_clone(&self) -> Result<Self, SharedCloneError> {
        Ok(Self {
            words: share(&self.words)?,
            length: self.length,
        })
    }

    /// Lend every word and the length to a sole owner.
    pub(crate) fn exclusive(&mut self) -> Option<Lent<'_, T>> {
        Some(Lent::new(Arc::get_mut(&mut self.words)?, &mut self.length))
    }
}

impl<T: Copy> Deref for Range<T> {
    type Target = [T];
    fn deref(&self) -> &[T] {
        &self.words[..self.length]
    }
}

#[cfg(test)]
mod tests {
    use super::admit_clone;
    use crate::SharedCloneError;

    /// The refusal stands at half of the greatest count.
    #[test]
    fn a_clone_is_refused_at_half_of_the_greatest_count() {
        assert_eq!(admit_clone(1), Ok(()));
        assert_eq!(admit_clone(usize::MAX / 2 - 1), Ok(()));
        assert_eq!(admit_clone(usize::MAX / 2), Err(SharedCloneError));
        assert_eq!(admit_clone(usize::MAX), Err(SharedCloneError));
    }
}
