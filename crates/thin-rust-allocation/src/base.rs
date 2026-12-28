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

/// Move all elements into an empty, preallocated vector.
///
/// The callback admits every piece of at most 256 bytes before the first element
/// moves, so a refusal or a panic leaves the source complete and the destination
/// empty.
pub(crate) fn relocate<T>(
    source: &mut Vec<T>,
    destination: &mut Vec<T>,
    mut checkpoint: impl FnMut(u64) -> Result<(), StorageError>,
) -> Result<(), StorageError> {
    assert!(destination.is_empty());
    assert!(destination.capacity() >= source.len());
    let bytes = source
        .len()
        .checked_mul(size_of::<T>())
        .ok_or(StorageError::SizeOverflow)?;
    let mut offset = 0;
    while offset < bytes {
        let count = (bytes - offset).min(256);
        checkpoint(count as u64)?;
        offset += count;
    }
    destination.append(source);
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
/// The refusal and the count are two steps. Threads that race at the limit pass
/// it by at most their number.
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

/// A counted value beside its counts. Only the storage that the value itself holds
/// is reserved with a refusal.
pub(crate) struct Counted<B>(Arc<B>);

impl<B> Counted<B> {
    #[expect(
        clippy::unnecessary_wraps,
        reason = "the native form of the same function refuses"
    )]
    pub(crate) fn try_new_with(value: impl FnOnce() -> B) -> Result<Self, SharedAllocError> {
        Ok(Self(Arc::new(value())))
    }

    pub(crate) fn try_clone(&self) -> Result<Self, SharedCloneError> {
        share(&self.0).map(Self)
    }

    pub(crate) fn get_mut(&mut self) -> Option<&mut B> {
        Arc::get_mut(&mut self.0)
    }
}

impl<B> Deref for Counted<B> {
    type Target = B;
    fn deref(&self) -> &B {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use alloc::rc::Rc;
    use alloc::vec::Vec;
    use core::cell::Cell;
    use core::sync::atomic::{AtomicUsize, Ordering};

    use super::admit_clone;
    use crate::{Memory, Resident, SharedCloneError, StorageError};

    /// The refusal stands at half of the greatest count.
    #[test]
    fn a_clone_is_refused_at_half_of_the_greatest_count() {
        assert_eq!(admit_clone(1), Ok(()));
        assert_eq!(admit_clone(usize::MAX / 2 - 1), Ok(()));
        assert_eq!(admit_clone(usize::MAX / 2), Err(SharedCloneError));
        assert_eq!(admit_clone(usize::MAX), Err(SharedCloneError));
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
        let mut destination = Vec::with_capacity(source.len() + 17);
        let pointer = source.as_ptr();
        let mut calls = 0;
        let refused = super::relocate(&mut source, &mut destination, |_| {
            calls += 1;
            if calls == 2 {
                Err(StorageError::AdmissionFailed)
            } else {
                Ok(())
            }
        });
        assert!(refused.is_err());
        assert_eq!(source.as_ptr(), pointer);
        assert_eq!(source.len(), 100);
        assert!(destination.is_empty());
        assert_eq!(drops.get(), 0);
        let mut calls = 0;
        let unwind = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            super::relocate(&mut source, &mut destination, |_| {
                calls += 1;
                assert!(calls != 2, "injected relocation callback panic");
                Ok(())
            })
        }));
        assert!(unwind.is_err());
        assert_eq!(source.len(), 100);
        assert!(destination.is_empty());
        super::relocate(&mut source, &mut destination, |_| Ok(())).unwrap();
        assert!(source.is_empty());
        assert_eq!(destination.len(), 100);
        drop(source);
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
}
